//! High-quality zero-GPU 4×4 SSAA scanline rasterizer for `inkless`.
//!
//! Renders full SVG documents (`Document`) into tightly packed RGBA8 [`Pixmap`] buffers
//! supporting `<use>`, nested `<svg>`, `<g>` transforms & group opacity, `<clipPath>`,
//! `<filter>`, `<text>` / `<tspan>`, linear & radial gradients (`objectBoundingBox` and
//! `userSpaceOnUse`), strokes via `inkless_geom::stroke_to_path`, wireframe mode, and
//! bounding-box overlays.

use inkless_font::{text_to_outlined_polygons, TextAnchor};
use inkless_geom::{rect_path, stroke_to_nonzero_path, Path, Point, Rect, Subpath, Transform};
use inkless_svg::{
    element_to_path, parse_svg_length, parse_svg_length_with_ref, Color, CssRule, Document,
    Element, FillRule, GradientDef, GradientStop, GradientUnits, Node, Paint, ResolvedStyle,
};

use crate::canvas::Pixmap;
use crate::filter::{apply_filter, filter_margin_px};

/// Region of the SVG document to export.
#[derive(Copy, Clone, Debug, PartialEq, Default)]
pub enum ExportArea {
    /// Export the document `viewBox` (page area).
    #[default]
    Page,
    /// Export the tight union of all visible elements (`doc.drawing_bbox()`).
    Drawing,
    /// Export an explicit rectangle in document user coordinates.
    Custom(Rect),
}

/// Configuration options for raster and vector rendering.
#[derive(Clone, Debug, PartialEq)]
pub struct RenderOptions {
    /// Explicit output width in pixels (aspect-preserving if `height` is `None`).
    pub width: Option<u32>,
    /// Explicit output height in pixels (aspect-preserving if `width` is `None`).
    pub height: Option<u32>,
    /// Output resolution in dots per inch (default `96.0`, matching CSS pixels).
    pub dpi: f64,
    /// Document region to frame in the output viewport.
    pub area: ExportArea,
    /// Optional element ID whose bounding box frames the export area.
    pub export_id: Option<String>,
    /// When `true` and `export_id` is set, only the matching element (and its subtree) is drawn.
    pub export_id_only: bool,
    /// Optional background fill color (`None` = transparent RGBA).
    pub background: Option<Color>,
    /// When `true`, renders all vector paths as crisp outlines instead of solid fills.
    pub wireframe: bool,
    /// When `true`, overlays colored element bounding boxes and ID labels.
    pub draw_bboxes: bool,
}

impl Default for RenderOptions {
    fn default() -> Self {
        Self {
            width: None,
            height: None,
            dpi: 96.0,
            area: ExportArea::Page,
            export_id: None,
            export_id_only: false,
            background: None,
            wireframe: false,
            draw_bboxes: false,
        }
    }
}

/// Computed viewport geometry mapping document user coordinates into output pixel space.
#[derive(Copy, Clone, Debug)]
pub(crate) struct Viewport {
    pub width: u32,
    pub height: u32,
    pub transform: Transform,
}

/// Computes the target pixel dimensions and document-to-pixel transform for `opts`.
pub(crate) fn compute_viewport(doc: &Document, opts: &RenderOptions) -> Result<Viewport, String> {
    let area_rect = if let Some(ref id) = opts.export_id {
        let clean = id.trim().strip_prefix('#').unwrap_or(id.trim());
        let geom = doc
            .query_id(clean)
            .ok_or_else(|| format!("export_id '{clean}' not found or not visible"))?;
        if !geom.visual_bbox.is_empty() {
            geom.visual_bbox
        } else if !geom.geom_bbox.is_empty() {
            geom.geom_bbox
        } else {
            return Err(format!("export_id '{clean}' has an empty bounding box"));
        }
    } else {
        match opts.area {
            ExportArea::Page => doc.view_box(),
            ExportArea::Drawing => {
                let b = doc.drawing_bbox();
                if b.is_empty() {
                    doc.view_box()
                } else {
                    b
                }
            }
            ExportArea::Custom(r) => r,
        }
    };

    if area_rect.is_empty() || area_rect.width() <= 0.0 || area_rect.height() <= 0.0 {
        return Err("export area has zero width or height".to_string());
    }

    let dpi_scale = if opts.dpi.is_finite() && opts.dpi > 0.0 {
        opts.dpi / 96.0
    } else {
        1.0
    };

    let (nat_w, nat_h) = if opts.export_id.is_none() && matches!(opts.area, ExportArea::Page) {
        (doc.width().max(1e-3), doc.height().max(1e-3))
    } else {
        (area_rect.width(), area_rect.height())
    };

    let (out_w, out_h) = match (opts.width, opts.height) {
        (Some(w), Some(h)) => (w.max(1), h.max(1)),
        (Some(w), None) => {
            let w = w.max(1);
            let h = ((w as f64) * area_rect.height() / area_rect.width())
                .round()
                .max(1.0) as u32;
            (w, h)
        }
        (None, Some(h)) => {
            let h = h.max(1);
            let w = ((h as f64) * area_rect.width() / area_rect.height())
                .round()
                .max(1.0) as u32;
            (w, h)
        }
        (None, None) => (
            (nat_w * dpi_scale).round().max(1.0) as u32,
            (nat_h * dpi_scale).round().max(1.0) as u32,
        ),
    };

    let sx = (out_w as f64) / area_rect.width();
    let sy = (out_h as f64) / area_rect.height();
    let scale = sx.min(sy);
    let pad_x = ((out_w as f64) - area_rect.width() * scale) * 0.5;
    let pad_y = ((out_h as f64) - area_rect.height() * scale) * 0.5;

    let transform = Transform::translate(pad_x, pad_y)
        .concat(Transform::scale(scale, scale))
        .concat(Transform::translate(-area_rect.min_x, -area_rect.min_y));

    Ok(Viewport {
        width: out_w,
        height: out_h,
        transform,
    })
}

/// Renders an SVG [`Document`] into an RGBA8 [`Pixmap`] using 4×4 SSAA scanline rasterization.
pub fn render_document(doc: &Document, opts: &RenderOptions) -> Result<Pixmap, String> {
    let vp = compute_viewport(doc, opts)?;
    let mut pixmap = Pixmap::new(vp.width, vp.height);

    if let Some(bg) = opts.background {
        pixmap.fill(bg);
    }

    let css_rules = doc.css_rules();
    let root_local = doc.root.local_style(&css_rules);
    let root_resolved = ResolvedStyle::default().resolve_child(&root_local);
    if !root_resolved.display_none {
        let root_transform = vp.transform.concat(doc.root.local_transform());
        let filter_id = if opts.export_id_only {
            opts.export_id
                .as_deref()
                .map(|s| s.trim().strip_prefix('#').unwrap_or(s.trim()))
        } else {
            None
        };

        let mut ctx = RenderCtx {
            doc,
            css_rules: &css_rules,
            opts,
            only_target_id: filter_id,
            use_stack: Vec::new(),
        };

        for child in doc.root.child_elements() {
            ctx.render_element(
                child,
                &root_resolved,
                root_transform,
                None,
                filter_id.is_none(),
                &mut pixmap,
            );
        }
    }

    if opts.draw_bboxes {
        draw_bbox_overlays(doc, &vp, &mut pixmap);
    }

    Ok(pixmap)
}

struct RenderCtx<'a> {
    doc: &'a Document,
    css_rules: &'a [CssRule],
    opts: &'a RenderOptions,
    only_target_id: Option<&'a str>,
    use_stack: Vec<&'a str>,
}

impl<'a> RenderCtx<'a> {
    fn render_element(
        &mut self,
        elem: &'a Element,
        parent_style: &ResolvedStyle,
        parent_transform: Transform,
        parent_clip: Option<&[u8]>,
        in_target: bool,
        target: &mut Pixmap,
    ) {
        if is_non_rendering_tag(&elem.tag) {
            return;
        }

        let local_style = elem.local_style(self.css_rules);
        let resolved = parent_style.resolve_child(&local_style);
        if resolved.display_none {
            return;
        }

        let now_in_target = in_target
            || self
                .only_target_id
                .is_some_and(|tid| elem.id() == Some(tid));

        // If restricting to a single export_id subtree, skip branches that cannot contain it.
        if !now_in_target {
            if let Some(tid) = self.only_target_id {
                if elem.find_by_id(tid).is_none() {
                    return;
                }
            }
        }

        let world_transform = parent_transform.concat(elem.local_transform());

        // Compute optional clip mask for this element/group.
        let own_clip = if !self.opts.wireframe {
            resolved.clip_path.as_deref().and_then(|cid| {
                self.build_clip_mask(
                    cid,
                    elem,
                    &resolved,
                    world_transform,
                    target.width,
                    target.height,
                    parent_clip,
                )
            })
        } else {
            None
        };
        let active_clip = own_clip.as_deref().or(parent_clip);

        // Handle SVG filter if present and not in wireframe mode.
        if !self.opts.wireframe && now_in_target {
            if let Some(ref fid) = resolved.filter {
                if let Some(filter_def) = self.doc.resolve_filter(fid) {
                    if !filter_def.primitives.is_empty() {
                        self.render_filtered_element(
                            elem,
                            &resolved,
                            world_transform,
                            active_clip,
                            &filter_def,
                            target,
                        );
                        return;
                    }
                }
            }
        }

        self.render_element_inner(
            elem,
            &resolved,
            world_transform,
            active_clip,
            now_in_target,
            target,
        );
    }

    fn render_filtered_element(
        &mut self,
        elem: &'a Element,
        resolved: &ResolvedStyle,
        world_transform: Transform,
        active_clip: Option<&[u8]>,
        filter_def: &inkless_svg::FilterDef,
        target: &mut Pixmap,
    ) {
        let sx = world_transform.a.hypot(world_transform.b).max(1e-3);
        let sy = world_transform.c.hypot(world_transform.d).max(1e-3);
        let (mx, my) = filter_margin_px(filter_def, sx, sy);

        // Estimate element pixel bounds (fallback to full target canvas for complex groups).
        let px_bounds = self
            .estimate_pixel_bbox(elem, resolved, world_transform)
            .unwrap_or_else(|| {
                Rect::from_xywh(0.0, 0.0, target.width as f64, target.height as f64)
            });

        let pad_x = mx as i32;
        let pad_y = my as i32;
        let tw = target.width as i32;
        let th = target.height as i32;

        let min_x = ((px_bounds.min_x.floor() as i32) - pad_x).max(-pad_x);
        let min_y = ((px_bounds.min_y.floor() as i32) - pad_y).max(-pad_y);
        let max_x = ((px_bounds.max_x.ceil() as i32) + pad_x).min(tw + pad_x);
        let max_y = ((px_bounds.max_y.ceil() as i32) + pad_y).min(th + pad_y);

        if max_x <= min_x || max_y <= min_y {
            return;
        }
        let off_w = (max_x - min_x) as u32;
        let off_h = (max_y - min_y) as u32;
        if off_w == 0 || off_h == 0 {
            return;
        }

        let mut offscreen = Pixmap::new(off_w, off_h);
        let shifted_transform =
            Transform::translate(-(min_x as f64), -(min_y as f64)).concat(world_transform);

        let mut no_filter_style = resolved.clone();
        no_filter_style.filter = None;
        no_filter_style.opacity = 1.0;

        self.render_element_inner(
            elem,
            &no_filter_style,
            shifted_transform,
            None,
            true,
            &mut offscreen,
        );

        let filtered = apply_filter(&offscreen, filter_def, sx, sy);
        target.composite_at(&filtered, min_x, min_y, resolved.opacity, active_clip);
    }

    fn render_element_inner(
        &mut self,
        elem: &'a Element,
        resolved: &ResolvedStyle,
        world_transform: Transform,
        active_clip: Option<&[u8]>,
        in_target: bool,
        target: &mut Pixmap,
    ) {
        match elem.tag.as_str() {
            "g" | "a" | "svg" => {
                let extra = if elem.tag == "svg" {
                    nested_svg_transform(elem)
                } else {
                    Transform::identity()
                };
                let group_transform = world_transform.concat(extra);
                let use_group_layer =
                    !self.opts.wireframe && in_target && resolved.opacity < 1.0 - 1e-6;

                if use_group_layer {
                    let mut layer = Pixmap::new(target.width, target.height);
                    let mut child_base = resolved.clone();
                    child_base.opacity = 1.0;
                    for child in elem.child_elements() {
                        self.render_element(
                            child,
                            &child_base,
                            group_transform,
                            None,
                            in_target,
                            &mut layer,
                        );
                    }
                    target.composite_at(&layer, 0, 0, resolved.opacity, active_clip);
                } else {
                    for child in elem.child_elements() {
                        self.render_element(
                            child,
                            resolved,
                            group_transform,
                            active_clip,
                            in_target,
                            target,
                        );
                    }
                }
            }
            "use" => {
                if !in_target || resolved.visibility_hidden {
                    return;
                }
                self.render_use_element(elem, resolved, world_transform, active_clip, target);
            }
            "text" => {
                if !in_target || resolved.visibility_hidden {
                    return;
                }
                self.render_text_element(elem, resolved, world_transform, active_clip, target);
            }
            "rect" | "circle" | "ellipse" | "line" | "polyline" | "polygon" | "path" => {
                if !in_target || resolved.visibility_hidden {
                    return;
                }
                if let Some(local_path) = element_to_path(elem, resolved) {
                    if !local_path.is_empty() {
                        self.render_shape_path(
                            &local_path,
                            resolved,
                            world_transform,
                            active_clip,
                            target,
                        );
                    }
                }
            }
            _ => {}
        }
    }

    fn render_use_element(
        &mut self,
        elem: &'a Element,
        resolved: &ResolvedStyle,
        world_transform: Transform,
        active_clip: Option<&[u8]>,
        target: &mut Pixmap,
    ) {
        let ux = parse_attr_length(elem, "x", 0.0);
        let uy = parse_attr_length(elem, "y", 0.0);
        let use_transform = world_transform.concat(Transform::translate(ux, uy));

        let Some(href) = elem.href() else {
            return;
        };
        let target_id = href.trim().strip_prefix('#').unwrap_or(href.trim());
        if target_id.is_empty() || self.use_stack.contains(&target_id) {
            return;
        }
        let Some(ref_elem) = self.doc.find_by_id(target_id) else {
            return;
        };

        self.use_stack.push(target_id);
        let use_layer = !self.opts.wireframe && resolved.opacity < 1.0 - 1e-6;

        let draw_target_into =
            |this: &mut Self, dst: &mut Pixmap, clip: Option<&[u8]>, style: &ResolvedStyle| {
                if ref_elem.tag == "symbol" {
                    let sym_transform = symbol_instance_transform(ref_elem, elem, use_transform);
                    let sym_style = style.resolve_child(&ref_elem.local_style(this.css_rules));
                    for child in ref_elem.child_elements() {
                        this.render_element(child, &sym_style, sym_transform, clip, true, dst);
                    }
                } else {
                    this.render_element(ref_elem, style, use_transform, clip, true, dst);
                }
            };

        if use_layer {
            let mut layer = Pixmap::new(target.width, target.height);
            let mut base_style = resolved.clone();
            base_style.opacity = 1.0;
            draw_target_into(self, &mut layer, None, &base_style);
            target.composite_at(&layer, 0, 0, resolved.opacity, active_clip);
        } else {
            draw_target_into(self, target, active_clip, resolved);
        }

        self.use_stack.pop();
    }

    fn render_text_element(
        &mut self,
        elem: &'a Element,
        resolved: &ResolvedStyle,
        world_transform: Transform,
        active_clip: Option<&[u8]>,
        target: &mut Pixmap,
    ) {
        let has_tspan = elem.child_elements().any(|c| c.tag == "tspan");
        if !has_tspan {
            let base_x = parse_attr_length_with_fs(elem, "x", 0.0, resolved.font_size);
            let base_y = parse_attr_length_with_fs(elem, "y", 0.0, resolved.font_size);
            let base_dx = parse_attr_length_with_fs(elem, "dx", 0.0, resolved.font_size);
            let base_dy = parse_attr_length_with_fs(elem, "dy", 0.0, resolved.font_size);
            let content = elem.text_content();
            let path = outlined_text_path(
                &content,
                resolved.font_size,
                base_x + base_dx,
                base_y + base_dy,
                resolved.text_anchor,
                resolved.font_weight_bold,
                resolved.font_style_italic,
                resolved.letter_spacing,
            );
            if !path.is_empty() {
                self.render_shape_path(&path, resolved, world_transform, active_clip, target);
            }
            return;
        }

        let base_x = parse_attr_length_with_fs(elem, "x", 0.0, resolved.font_size);
        let base_y = parse_attr_length_with_fs(elem, "y", 0.0, resolved.font_size);
        let mut cur_x = base_x + parse_attr_length_with_fs(elem, "dx", 0.0, resolved.font_size);
        let mut cur_y = base_y + parse_attr_length_with_fs(elem, "dy", 0.0, resolved.font_size);

        for child in &elem.children {
            match child {
                Node::Text(t) => {
                    if !t.trim().is_empty() {
                        let path = outlined_text_path(
                            t,
                            resolved.font_size,
                            cur_x,
                            cur_y,
                            resolved.text_anchor,
                            resolved.font_weight_bold,
                            resolved.font_style_italic,
                            resolved.letter_spacing,
                        );
                        if !path.is_empty() {
                            self.render_shape_path(
                                &path,
                                resolved,
                                world_transform,
                                active_clip,
                                target,
                            );
                        }
                        let m = inkless_font::measure_text(
                            t,
                            resolved.font_size,
                            cur_x,
                            cur_y,
                            resolved.text_anchor,
                            resolved.letter_spacing,
                        );
                        cur_x += m.width;
                    }
                }
                Node::Element(span) if span.tag == "tspan" => {
                    let span_style = resolved.resolve_child(&span.local_style(self.css_rules));
                    if let Some(sx) = span
                        .attr("x")
                        .and_then(|s| parse_svg_length_with_ref(s, 100.0, span_style.font_size))
                    {
                        cur_x = sx;
                    }
                    if let Some(sy) = span
                        .attr("y")
                        .and_then(|s| parse_svg_length_with_ref(s, 100.0, span_style.font_size))
                    {
                        cur_y = sy;
                    }
                    cur_x += parse_attr_length_with_fs(span, "dx", 0.0, span_style.font_size);
                    cur_y += parse_attr_length_with_fs(span, "dy", 0.0, span_style.font_size);

                    let content = span.text_content();
                    if !content.is_empty() {
                        let path = outlined_text_path(
                            &content,
                            span_style.font_size,
                            cur_x,
                            cur_y,
                            span_style.text_anchor,
                            span_style.font_weight_bold,
                            span_style.font_style_italic,
                            span_style.letter_spacing,
                        );
                        if !path.is_empty() {
                            self.render_shape_path(
                                &path,
                                &span_style,
                                world_transform,
                                active_clip,
                                target,
                            );
                        }
                        let m = inkless_font::measure_text(
                            &content,
                            span_style.font_size,
                            cur_x,
                            cur_y,
                            span_style.text_anchor,
                            span_style.letter_spacing,
                        );
                        cur_x += m.width;
                    }
                }
                _ => {}
            }
        }
    }

    fn render_shape_path(
        &self,
        local_path: &Path,
        resolved: &ResolvedStyle,
        world_transform: Transform,
        active_clip: Option<&[u8]>,
        target: &mut Pixmap,
    ) {
        let px_path = local_path.transform(world_transform);

        if self.opts.wireframe {
            stroke_path_wireframe(&px_path, 1.25, Color::rgba(29, 78, 216, 220), target);
            return;
        }

        let elem_opacity = resolved.opacity.clamp(0.0, 1.0);
        if elem_opacity <= 0.0 {
            return;
        }

        let local_bbox = local_path.bbox();

        // 1. Fill pass
        let fill_alpha = (resolved.fill_opacity * elem_opacity).clamp(0.0, 1.0);
        if fill_alpha > 0.0 && !matches!(resolved.fill, Paint::None) {
            if let Some(shader) = self.build_shader(
                &resolved.fill,
                resolved,
                local_bbox,
                world_transform,
                fill_alpha,
            ) {
                rasterize_path(&px_path, resolved.fill_rule, &shader, active_clip, target);
            }
        }

        // 2. Stroke pass (via inkless_geom::stroke_to_path)
        let stroke_alpha = (resolved.stroke_opacity * elem_opacity).clamp(0.0, 1.0);
        if stroke_alpha > 0.0 && resolved.has_visible_stroke() {
            let scale = world_transform
                .a
                .hypot(world_transform.b)
                .max(world_transform.c.hypot(world_transform.d))
                .max(1e-3);
            let tol = (0.35 / scale).clamp(0.02, 1.0);
            let dash = if resolved.stroke_dasharray.is_empty() {
                None
            } else {
                Some(resolved.stroke_dasharray.as_slice())
            };
            let stroke_local = stroke_to_nonzero_path(
                local_path,
                resolved.stroke_width,
                resolved.stroke_linecap,
                resolved.stroke_linejoin,
                resolved.stroke_miterlimit,
                dash,
                tol,
            );
            if !stroke_local.is_empty() {
                let stroke_px = stroke_local.transform(world_transform);
                if let Some(shader) = self.build_shader(
                    &resolved.stroke,
                    resolved,
                    local_bbox,
                    world_transform,
                    stroke_alpha,
                ) {
                    rasterize_path(&stroke_px, FillRule::NonZero, &shader, active_clip, target);
                }
            }
        }
    }

    fn build_shader(
        &self,
        paint: &Paint,
        resolved: &ResolvedStyle,
        local_bbox: Rect,
        world_transform: Transform,
        opacity: f64,
    ) -> Option<PaintShader> {
        match paint {
            Paint::None => None,
            Paint::Color(c) => Some(PaintShader::Solid(c.with_opacity(opacity))),
            Paint::CurrentColor => Some(PaintShader::Solid(resolved.color.with_opacity(opacity))),
            Paint::Url(id) => {
                let grad = self.doc.resolve_gradient(id)?;
                Some(PaintShader::from_gradient(
                    &grad,
                    local_bbox,
                    world_transform,
                    opacity,
                ))
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn build_clip_mask(
        &self,
        clip_id: &str,
        elem: &Element,
        resolved: &ResolvedStyle,
        world_transform: Transform,
        width: u32,
        height: u32,
        parent_clip: Option<&[u8]>,
    ) -> Option<Vec<u8>> {
        let clean = clip_id.trim().strip_prefix('#').unwrap_or(clip_id.trim());
        let clip_el = self.doc.find_by_id(clean)?;
        if clip_el.tag != "clipPath" {
            return None;
        }
        let clip_paths = self.doc.resolve_clip_paths(clean);
        let obj_bbox = clip_el.attr("clipPathUnits") == Some("objectBoundingBox");

        let clip_transform = if obj_bbox {
            let local_bbox = element_to_path(elem, resolved)
                .map(|p| p.bbox())
                .unwrap_or_else(Rect::empty);
            if local_bbox.is_empty() {
                world_transform
            } else {
                world_transform
                    .concat(Transform::translate(local_bbox.min_x, local_bbox.min_y))
                    .concat(Transform::scale(local_bbox.width(), local_bbox.height()))
            }
        } else {
            world_transform
        };

        let clip_rule = clip_el
            .get_style_prop("clip-rule")
            .and_then(|s| FillRule::parse(&s))
            .unwrap_or(FillRule::NonZero);

        let mut mask = vec![0u8; (width as usize).saturating_mul(height as usize)];
        for cp in &clip_paths {
            let px_cp = cp.transform(clip_transform);
            rasterize_into_mask(&px_cp, clip_rule, width, height, &mut mask);
        }

        if let Some(parent) = parent_clip {
            for (m, &p) in mask.iter_mut().zip(parent.iter()) {
                *m = (((*m as u16) * (p as u16) + 127) / 255) as u8;
            }
        }

        Some(mask)
    }

    fn estimate_pixel_bbox(
        &self,
        elem: &Element,
        resolved: &ResolvedStyle,
        world_transform: Transform,
    ) -> Option<Rect> {
        if let Some(p) = element_to_path(elem, resolved) {
            if !p.is_empty() {
                let mut b = p.transform(world_transform).bbox();
                if resolved.has_visible_stroke() {
                    let s = world_transform
                        .a
                        .hypot(world_transform.b)
                        .max(world_transform.c.hypot(world_transform.d));
                    b = b.expand(0.5 * resolved.stroke_width * s);
                }
                if !b.is_empty() {
                    return Some(b);
                }
            }
        }
        None
    }
}

/// Converts outlined vector text polygons directly into a geometric [`Path`].
#[allow(clippy::too_many_arguments)]
pub(crate) fn outlined_text_path(
    text: &str,
    font_size: f64,
    x: f64,
    y: f64,
    anchor: TextAnchor,
    bold: bool,
    italic: bool,
    letter_spacing: f64,
) -> Path {
    let polys =
        text_to_outlined_polygons(text, font_size, x, y, anchor, bold, italic, letter_spacing);
    let mut path = Path::new();
    for poly in polys {
        if poly.len() < 3 {
            continue;
        }
        path.move_to(Point::new(poly[0].0, poly[0].1));
        for &(px, py) in &poly[1..] {
            path.line_to(Point::new(px, py));
        }
        path.close();
    }
    path
}

// ---------------------------------------------------------------------------
// Paint Shaders (Solid, Linear Gradient, Radial Gradient)
// ---------------------------------------------------------------------------

enum PaintShader {
    Solid(Color),
    Linear {
        x1: f64,
        y1: f64,
        dx: f64,
        dy: f64,
        inv_len_sq: f64,
        pixel_to_grad: Transform,
        stops: Vec<GradientStop>,
        opacity: f64,
    },
    Radial {
        cx: f64,
        cy: f64,
        r: f64,
        fx: f64,
        fy: f64,
        pixel_to_grad: Transform,
        stops: Vec<GradientStop>,
        opacity: f64,
    },
}

impl PaintShader {
    fn from_gradient(
        grad: &GradientDef,
        local_bbox: Rect,
        world_transform: Transform,
        opacity: f64,
    ) -> Self {
        let build_inv = |units: GradientUnits, grad_t: Transform| -> Option<Transform> {
            let base = match units {
                GradientUnits::ObjectBoundingBox => {
                    if local_bbox.is_empty()
                        || local_bbox.width() <= 1e-12
                        || local_bbox.height() <= 1e-12
                    {
                        return None;
                    }
                    world_transform
                        .concat(Transform::translate(local_bbox.min_x, local_bbox.min_y))
                        .concat(Transform::scale(local_bbox.width(), local_bbox.height()))
                }
                GradientUnits::UserSpaceOnUse => world_transform,
            };
            base.concat(grad_t).invert()
        };

        match grad {
            GradientDef::Linear {
                x1,
                y1,
                x2,
                y2,
                units,
                transform,
                stops,
            } => {
                let mut sorted = stops.clone();
                sorted.sort_by(|a, b| a.offset.total_cmp(&b.offset));
                let Some(inv) = build_inv(*units, *transform) else {
                    let fallback = sample_stops(&sorted, 0.0, opacity);
                    return PaintShader::Solid(fallback);
                };
                let dx = x2 - x1;
                let dy = y2 - y1;
                let len_sq = dx * dx + dy * dy;
                let inv_len_sq = if len_sq > 1e-18 { 1.0 / len_sq } else { 0.0 };
                PaintShader::Linear {
                    x1: *x1,
                    y1: *y1,
                    dx,
                    dy,
                    inv_len_sq,
                    pixel_to_grad: inv,
                    stops: sorted,
                    opacity,
                }
            }
            GradientDef::Radial {
                cx,
                cy,
                r,
                fx,
                fy,
                units,
                transform,
                stops,
            } => {
                let mut sorted = stops.clone();
                sorted.sort_by(|a, b| a.offset.total_cmp(&b.offset));
                let Some(inv) = build_inv(*units, *transform) else {
                    let fallback = sample_stops(&sorted, 1.0, opacity);
                    return PaintShader::Solid(fallback);
                };
                // Clamp focal point strictly inside radius per SVG spec.
                let r_pos = r.max(0.0);
                let mut fx_c = *fx;
                let mut fy_c = *fy;
                if r_pos > 1e-12 {
                    let dfx = fx_c - cx;
                    let dfy = fy_c - cy;
                    let dist = dfx.hypot(dfy);
                    let max_f = r_pos * 0.999;
                    if dist > max_f {
                        let scale = max_f / dist;
                        fx_c = cx + dfx * scale;
                        fy_c = cy + dfy * scale;
                    }
                }
                PaintShader::Radial {
                    cx: *cx,
                    cy: *cy,
                    r: r_pos,
                    fx: fx_c,
                    fy: fy_c,
                    pixel_to_grad: inv,
                    stops: sorted,
                    opacity,
                }
            }
        }
    }

    #[inline]
    fn sample(&self, px: f64, py: f64) -> Color {
        match self {
            PaintShader::Solid(c) => *c,
            PaintShader::Linear {
                x1,
                y1,
                dx,
                dy,
                inv_len_sq,
                pixel_to_grad,
                stops,
                opacity,
            } => {
                let g = pixel_to_grad.apply(Point::new(px, py));
                let t = if *inv_len_sq == 0.0 {
                    0.0
                } else {
                    (((g.x - x1) * dx + (g.y - y1) * dy) * inv_len_sq).clamp(0.0, 1.0)
                };
                sample_stops(stops, t, *opacity)
            }
            PaintShader::Radial {
                cx,
                cy,
                r,
                fx,
                fy,
                pixel_to_grad,
                stops,
                opacity,
            } => {
                if *r <= 1e-12 {
                    return sample_stops(stops, 1.0, *opacity);
                }
                let g = pixel_to_grad.apply(Point::new(px, py));
                let dfx = fx - cx;
                let dfy = fy - cy;
                let t = if dfx.hypot(dfy) < 1e-9 {
                    ((g.x - cx).hypot(g.y - cy) / r).clamp(0.0, 1.0)
                } else {
                    let dx = g.x - fx;
                    let dy = g.y - fy;
                    let a = dx * dx + dy * dy;
                    if a < 1e-18 {
                        0.0
                    } else {
                        let b = 2.0 * (dx * dfx + dy * dfy);
                        let c = dfx * dfx + dfy * dfy - r * r;
                        let disc = (b * b - 4.0 * a * c).max(0.0);
                        let s = (-b + disc.sqrt()) / (2.0 * a);
                        if s <= 1e-12 {
                            1.0
                        } else {
                            (1.0 / s).clamp(0.0, 1.0)
                        }
                    }
                };
                sample_stops(stops, t, *opacity)
            }
        }
    }
}

pub(crate) fn sample_stops(stops: &[GradientStop], t: f64, opacity: f64) -> Color {
    if stops.is_empty() {
        return Color::TRANSPARENT;
    }
    let t = t.clamp(0.0, 1.0);
    if stops.len() == 1 || t <= stops[0].offset {
        return stops[0].color.with_opacity(stops[0].opacity * opacity);
    }
    let last = &stops[stops.len() - 1];
    if t >= last.offset {
        return last.color.with_opacity(last.opacity * opacity);
    }

    for pair in stops.windows(2) {
        let s0 = &pair[0];
        let s1 = &pair[1];
        if t <= s1.offset {
            let span = s1.offset - s0.offset;
            let u = if span <= 1e-12 {
                1.0
            } else {
                ((t - s0.offset) / span).clamp(0.0, 1.0)
            };
            let lerp = |a: u8, b: u8| -> u8 {
                ((a as f64) + ((b as f64) - (a as f64)) * u)
                    .round()
                    .clamp(0.0, 255.0) as u8
            };
            let a0 = (s0.color.a as f64) * s0.opacity.clamp(0.0, 1.0);
            let a1 = (s1.color.a as f64) * s1.opacity.clamp(0.0, 1.0);
            let a = ((a0 + (a1 - a0) * u) * opacity.clamp(0.0, 1.0))
                .round()
                .clamp(0.0, 255.0) as u8;
            return Color::rgba(
                lerp(s0.color.r, s1.color.r),
                lerp(s0.color.g, s1.color.g),
                lerp(s0.color.b, s1.color.b),
                a,
            );
        }
    }

    last.color.with_opacity(last.opacity * opacity)
}

// ---------------------------------------------------------------------------
// 4×4 SSAA Active-Edge Scanline Rasterizer
// ---------------------------------------------------------------------------

#[derive(Copy, Clone, Debug)]
struct Edge {
    y_min: f64,
    y_max: f64,
    x_top: f64,
    dx_dy: f64,
    dir: i8,
}

fn build_edges(
    path: &Path,
    canvas_w: u32,
    canvas_h: u32,
) -> Option<(Vec<Edge>, u32, u32, u32, u32)> {
    if path.is_empty() || canvas_w == 0 || canvas_h == 0 {
        return None;
    }

    // Quick bounding-box cull against canvas before flattening.
    let bbox = path.bbox();
    if bbox.is_empty()
        || bbox.max_x <= 0.0
        || bbox.max_y <= 0.0
        || bbox.min_x >= canvas_w as f64
        || bbox.min_y >= canvas_h as f64
    {
        return None;
    }

    let subpaths = path.flatten(0.25);
    let mut edges = Vec::new();
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;

    for sp in &subpaths {
        let n = sp.points.len();
        if n < 2 {
            continue;
        }
        // SVG fills always implicitly close open subpaths.
        for i in 0..n {
            let p0 = sp.points[i];
            let p1 = sp.points[(i + 1) % n];
            let dy = p1.y - p0.y;
            if dy.abs() < 1e-9 {
                continue;
            }
            min_x = min_x.min(p0.x).min(p1.x);
            max_x = max_x.max(p0.x).max(p1.x);
            min_y = min_y.min(p0.y).min(p1.y);
            max_y = max_y.max(p0.y).max(p1.y);

            if p0.y < p1.y {
                edges.push(Edge {
                    y_min: p0.y,
                    y_max: p1.y,
                    x_top: p0.x,
                    dx_dy: (p1.x - p0.x) / dy,
                    dir: 1,
                });
            } else {
                edges.push(Edge {
                    y_min: p1.y,
                    y_max: p0.y,
                    x_top: p1.x,
                    dx_dy: (p0.x - p1.x) / (-dy),
                    dir: -1,
                });
            }
        }
    }

    if edges.is_empty() {
        return None;
    }

    let px_min_x = (min_x.floor() as i32).clamp(0, canvas_w as i32 - 1) as u32;
    let px_max_x = (max_x.ceil() as i32).clamp(0, canvas_w as i32 - 1) as u32;
    let px_min_y = (min_y.floor() as i32).clamp(0, canvas_h as i32 - 1) as u32;
    let px_max_y = (max_y.ceil() as i32).clamp(0, canvas_h as i32 - 1) as u32;

    if max_x <= 0.0 || max_y <= 0.0 || min_x >= canvas_w as f64 || min_y >= canvas_h as f64 {
        return None;
    }

    edges.sort_unstable_by(|a, b| a.y_min.total_cmp(&b.y_min));
    Some((edges, px_min_x, px_min_y, px_max_x, px_max_y))
}

fn scanline_subpixel_coverage(
    edges: &[Edge],
    fill_rule: FillRule,
    px_min_x: u32,
    px_min_y: u32,
    px_max_x: u32,
    px_max_y: u32,
    mut on_row: impl FnMut(u32, &[u8]),
) {
    let span_w = (px_max_x - px_min_x + 1) as usize;
    let sub_min_x = (px_min_x as i32) * 4;
    let sub_max_x = ((px_max_x as i32) + 1) * 4;

    let mut coverage = vec![0u8; span_w];
    let mut active: Vec<Edge> = Vec::with_capacity(64);
    let mut crossings: Vec<(f64, i8)> = Vec::with_capacity(64);
    let mut next_edge = 0usize;

    // Fast-forward edges completely above px_min_y.
    let first_sy = (px_min_y as f64) + 0.125;
    while next_edge < edges.len() && edges[next_edge].y_min <= first_sy {
        if edges[next_edge].y_max > first_sy {
            active.push(edges[next_edge]);
        }
        next_edge += 1;
    }

    for y in px_min_y..=px_max_y {
        coverage.fill(0);

        for sub_y in 0..4 {
            let sy = (y as f64) + ((sub_y as f64) + 0.5) * 0.25;

            while next_edge < edges.len() && edges[next_edge].y_min <= sy {
                if edges[next_edge].y_max > sy {
                    active.push(edges[next_edge]);
                }
                next_edge += 1;
            }
            active.retain(|e| e.y_max > sy);

            if active.is_empty() {
                continue;
            }

            crossings.clear();
            for e in &active {
                let x = e.x_top + (sy - e.y_min) * e.dx_dy;
                crossings.push((x, e.dir));
            }
            crossings.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));

            let mut winding = 0i32;
            for i in 0..crossings.len().saturating_sub(1) {
                winding += crossings[i].1 as i32;
                let inside = match fill_rule {
                    FillRule::NonZero => winding != 0,
                    FillRule::EvenOdd => (winding & 1) != 0,
                };
                if !inside {
                    continue;
                }
                let x0 = crossings[i].0;
                let x1 = crossings[i + 1].0;
                if x1 <= x0 {
                    continue;
                }

                // Subpixel center k in pixel px lies at px + (k + 0.5)/4 => 4*px + k + 0.5.
                let s0 = ((x0 * 4.0 - 0.5).ceil() as i32).clamp(sub_min_x, sub_max_x);
                let s1 = ((x1 * 4.0 - 0.5).ceil() as i32).clamp(sub_min_x, sub_max_x);
                if s0 >= s1 {
                    continue;
                }

                let p0 = (s0 >> 2) as u32;
                let p1 = ((s1 - 1) >> 2) as u32;
                if p0 == p1 {
                    coverage[(p0 - px_min_x) as usize] += (s1 - s0) as u8;
                } else {
                    let left_count = (((p0 as i32) + 1) * 4 - s0) as u8;
                    coverage[(p0 - px_min_x) as usize] += left_count;

                    let mid_start = ((p0 + 1) - px_min_x) as usize;
                    let mid_end = (p1 - px_min_x) as usize;
                    for c in &mut coverage[mid_start..mid_end] {
                        *c += 4;
                    }

                    let right_count = (s1 - (p1 as i32) * 4) as u8;
                    coverage[(p1 - px_min_x) as usize] += right_count;
                }
            }
        }

        on_row(y, &coverage);
    }
}

fn rasterize_path(
    path: &Path,
    fill_rule: FillRule,
    shader: &PaintShader,
    clip_mask: Option<&[u8]>,
    target: &mut Pixmap,
) {
    let Some((edges, px_min_x, px_min_y, px_max_x, px_max_y)) =
        build_edges(path, target.width, target.height)
    else {
        return;
    };

    let width_usize = target.width as usize;

    match shader {
        PaintShader::Solid(color) => {
            if color.a == 0 {
                return;
            }
            let r = color.r;
            let g = color.g;
            let b = color.b;
            let base_a = color.a as u16;

            scanline_subpixel_coverage(
                &edges,
                fill_rule,
                px_min_x,
                px_min_y,
                px_max_x,
                px_max_y,
                |y, cov_row| {
                    let row_px = (y as usize) * width_usize;
                    for (dx, &cov) in cov_row.iter().enumerate() {
                        if cov == 0 {
                            continue;
                        }
                        let px = (px_min_x as usize) + dx;
                        let mut a = ((base_a * (cov as u16) + 8) >> 4) as u8;
                        if a == 0 {
                            continue;
                        }
                        if let Some(mask) = clip_mask {
                            let ma = mask[row_px + px];
                            if ma == 0 {
                                continue;
                            }
                            if ma < 255 {
                                a = (((a as u16) * (ma as u16) + 127) / 255) as u8;
                                if a == 0 {
                                    continue;
                                }
                            }
                        }
                        let idx = (row_px + px) * 4;
                        target.blend_pixel_unchecked(idx, r, g, b, a);
                    }
                },
            );
        }
        _ => {
            scanline_subpixel_coverage(
                &edges,
                fill_rule,
                px_min_x,
                px_min_y,
                px_max_x,
                px_max_y,
                |y, cov_row| {
                    let row_px = (y as usize) * width_usize;
                    let py = (y as f64) + 0.5;
                    for (dx, &cov) in cov_row.iter().enumerate() {
                        if cov == 0 {
                            continue;
                        }
                        let px = (px_min_x as usize) + dx;
                        let mut c = shader.sample((px as f64) + 0.5, py);
                        if c.a == 0 {
                            continue;
                        }
                        c.a = (((c.a as u16) * (cov as u16) + 8) >> 4) as u8;
                        if c.a == 0 {
                            continue;
                        }
                        if let Some(mask) = clip_mask {
                            let ma = mask[row_px + px];
                            if ma == 0 {
                                continue;
                            }
                            if ma < 255 {
                                c.a = (((c.a as u16) * (ma as u16) + 127) / 255) as u8;
                                if c.a == 0 {
                                    continue;
                                }
                            }
                        }
                        let idx = (row_px + px) * 4;
                        target.blend_pixel_unchecked(idx, c.r, c.g, c.b, c.a);
                    }
                },
            );
        }
    }
}

fn rasterize_into_mask(path: &Path, fill_rule: FillRule, width: u32, height: u32, mask: &mut [u8]) {
    let Some((edges, px_min_x, px_min_y, px_max_x, px_max_y)) = build_edges(path, width, height)
    else {
        return;
    };
    let width_usize = width as usize;
    scanline_subpixel_coverage(
        &edges,
        fill_rule,
        px_min_x,
        px_min_y,
        px_max_x,
        px_max_y,
        |y, cov_row| {
            let row_px = (y as usize) * width_usize;
            for (dx, &cov) in cov_row.iter().enumerate() {
                if cov == 0 {
                    continue;
                }
                let a = (((cov as u16) * 255 + 8) >> 4) as u8;
                let slot = &mut mask[row_px + (px_min_x as usize) + dx];
                if a > *slot {
                    *slot = a;
                }
            }
        },
    );
}

// ---------------------------------------------------------------------------
// Fast Pixel-Space Drawing Helpers (used for Wireframe, BBoxes, & Audit Sheet)
// ---------------------------------------------------------------------------

/// Fills a pixel-space [`Path`] with a solid color using 4×4 SSAA.
pub(crate) fn fill_solid_path(path: &Path, color: Color, target: &mut Pixmap) {
    let shader = PaintShader::Solid(color);
    rasterize_path(path, FillRule::NonZero, &shader, None, target);
}

/// Fast O(N) thin-outline stroker for wireframe and diagnostic overlays (avoids boolean union).
pub(crate) fn stroke_path_wireframe(path: &Path, width_px: f64, color: Color, target: &mut Pixmap) {
    if path.is_empty() || width_px <= 0.0 || color.a == 0 {
        return;
    }
    let half_w = (width_px * 0.5).max(0.4);
    let subpaths = path.flatten(0.5);
    let mut outline = Path::new();
    for sp in &subpaths {
        append_fast_stroke_quads(sp, half_w, &mut outline);
    }
    if !outline.is_empty() {
        fill_solid_path(&outline, color, target);
    }
}

fn append_fast_stroke_quads(sp: &Subpath, half_w: f64, out: &mut Path) {
    let n = sp.points.len();
    if n < 2 {
        return;
    }
    let seg_count = if sp.closed { n } else { n - 1 };
    for i in 0..seg_count {
        let a = sp.points[i];
        let b = sp.points[(i + 1) % n];
        let d = b - a;
        let len = d.len();
        if len <= 1e-6 {
            continue;
        }
        let nx = (-d.y / len) * half_w;
        let ny = (d.x / len) * half_w;
        out.move_to(Point::new(a.x + nx, a.y + ny));
        out.line_to(Point::new(b.x + nx, b.y + ny));
        out.line_to(Point::new(b.x - nx, b.y - ny));
        out.line_to(Point::new(a.x - nx, a.y - ny));
        out.close();
    }
}

/// Draws a filled axis-aligned pixel rectangle (alpha-blended).
pub(crate) fn fill_rect_px(x: i32, y: i32, w: i32, h: i32, color: Color, target: &mut Pixmap) {
    if w <= 0 || h <= 0 || color.a == 0 {
        return;
    }
    let x0 = x.max(0).min(target.width as i32);
    let y0 = y.max(0).min(target.height as i32);
    let x1 = (x + w).max(0).min(target.width as i32);
    let y1 = (y + h).max(0).min(target.height as i32);
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    let stride = target.width as usize;
    for py in y0..y1 {
        let row = (py as usize) * stride;
        for px in x0..x1 {
            let idx = (row + (px as usize)) * 4;
            target.blend_pixel_unchecked(idx, color.r, color.g, color.b, color.a);
        }
    }
}

/// Draws a crisp axis-aligned rectangle outline of `thickness` pixels.
pub(crate) fn draw_rect_outline_px(rect: Rect, thickness: i32, color: Color, target: &mut Pixmap) {
    if rect.is_empty() || thickness <= 0 || color.a == 0 {
        return;
    }
    let x0 = rect.min_x.floor() as i32;
    let y0 = rect.min_y.floor() as i32;
    let x1 = rect.max_x.ceil() as i32;
    let y1 = rect.max_y.ceil() as i32;
    let w = (x1 - x0).max(1);
    let h = (y1 - y0).max(1);
    let t = thickness;

    // Top, bottom, left, right borders
    fill_rect_px(x0, y0, w, t, color, target);
    fill_rect_px(x0, (y1 - t).max(y0), w, t, color, target);
    fill_rect_px(x0, y0 + t, t, (h - 2 * t).max(0), color, target);
    fill_rect_px(
        (x1 - t).max(x0),
        y0 + t,
        t,
        (h - 2 * t).max(0),
        color,
        target,
    );
}

/// Draws a readable text pill label via `inkless-font` at pixel coordinates `(x, y)` (top-left).
pub(crate) fn draw_text_pill(
    text: &str,
    x: f64,
    y: f64,
    font_size: f64,
    bg: Color,
    fg: Color,
    target: &mut Pixmap,
) {
    if text.is_empty() {
        return;
    }
    let pad_x = (font_size * 0.35).ceil();
    let pad_y = (font_size * 0.25).ceil();
    let metrics = inkless_font::measure_text(text, font_size, 0.0, 0.0, TextAnchor::Start, 0.0);
    let box_w = (metrics.width + pad_x * 2.0).ceil();
    let box_h = (metrics.ascent + metrics.descent + pad_y * 2.0).ceil();

    let max_x = ((target.width as f64) - box_w).max(0.0);
    let max_y = ((target.height as f64) - box_h).max(0.0);
    let bx = x.clamp(0.0, max_x);
    let by = y.clamp(0.0, max_y);

    let bg_path = rect_path(bx, by, box_w, box_h, 2.5, 2.5);
    fill_solid_path(&bg_path, bg, target);

    let baseline_y = by + pad_y + metrics.ascent;
    let text_path = outlined_text_path(
        text,
        font_size,
        bx + pad_x,
        baseline_y,
        TextAnchor::Start,
        true,
        false,
        0.0,
    );
    fill_solid_path(&text_path, fg, target);
}

/// Overlays colored bounding boxes and ID labels for every visible drawable element.
pub(crate) fn draw_bbox_overlays(doc: &Document, vp: &Viewport, target: &mut Pixmap) {
    const PALETTE: [Color; 6] = [
        Color::rgb(37, 99, 235),  // Blue
        Color::rgb(13, 148, 136), // Teal
        Color::rgb(147, 51, 234), // Purple
        Color::rgb(234, 88, 12),  // Orange
        Color::rgb(219, 39, 119), // Pink
        Color::rgb(22, 163, 74),  // Green
    ];

    let queried = doc.query_all();
    let mut color_idx = 0usize;
    for geom in &queried {
        if !is_drawable_leaf(&geom.tag) || geom.visual_bbox.is_empty() {
            continue;
        }
        let px_rect = geom.visual_bbox.transform(vp.transform);
        let col = PALETTE[color_idx % PALETTE.len()];
        color_idx += 1;

        draw_rect_outline_px(px_rect, 1, col, target);

        if !geom.id.is_empty() {
            let label = if geom.id.len() > 20 {
                format!("{}..", &geom.id[..18])
            } else {
                geom.id.clone()
            };
            let bg = Color::rgba(col.r, col.g, col.b, 215);
            draw_text_pill(
                &label,
                px_rect.min_x.max(1.0),
                (px_rect.min_y - 13.0).max(1.0),
                8.5,
                bg,
                Color::WHITE,
                target,
            );
        }
    }
}

// ---------------------------------------------------------------------------
// SVG DOM Helpers (mirroring inkless-svg conventions)
// ---------------------------------------------------------------------------

pub(crate) fn is_non_rendering_tag(tag: &str) -> bool {
    matches!(
        tag,
        "defs"
            | "style"
            | "title"
            | "desc"
            | "metadata"
            | "clipPath"
            | "mask"
            | "filter"
            | "linearGradient"
            | "radialGradient"
            | "pattern"
            | "symbol"
            | "marker"
            | "sodipodi:namedview"
            | "namedview"
    )
}

pub(crate) fn is_drawable_leaf(tag: &str) -> bool {
    matches!(
        tag,
        "rect" | "circle" | "ellipse" | "line" | "polyline" | "polygon" | "path" | "text" | "use"
    )
}

pub(crate) fn parse_attr_length(elem: &Element, name: &str, default: f64) -> f64 {
    elem.attr(name)
        .and_then(parse_svg_length)
        .unwrap_or(default)
}

pub(crate) fn parse_attr_length_with_fs(
    elem: &Element,
    name: &str,
    default: f64,
    font_size: f64,
) -> f64 {
    elem.attr(name)
        .and_then(|s| parse_svg_length_with_ref(s, 100.0, font_size))
        .unwrap_or(default)
}

pub(crate) fn parse_view_box_attr(raw: Option<&str>) -> Option<Rect> {
    let s = raw?.trim();
    let nums: Vec<f64> = s
        .split(|c: char| c.is_ascii_whitespace() || c == ',')
        .filter(|tok| !tok.is_empty())
        .filter_map(|tok| tok.parse::<f64>().ok())
        .collect();
    if nums.len() == 4 && nums[2] > 0.0 && nums[3] > 0.0 {
        Some(Rect::from_xywh(nums[0], nums[1], nums[2], nums[3]))
    } else {
        None
    }
}

pub(crate) fn nested_svg_transform(elem: &Element) -> Transform {
    let x = parse_attr_length(elem, "x", 0.0);
    let y = parse_attr_length(elem, "y", 0.0);
    let mut t = Transform::translate(x, y);
    if let Some(vb) = parse_view_box_attr(elem.attr("viewBox")) {
        if vb.width() > 0.0 && vb.height() > 0.0 {
            let w = parse_attr_length(elem, "width", vb.width());
            let h = parse_attr_length(elem, "height", vb.height());
            if w > 0.0 && h > 0.0 {
                t = t
                    .concat(Transform::scale(w / vb.width(), h / vb.height()))
                    .concat(Transform::translate(-vb.min_x, -vb.min_y));
            }
        }
    }
    t
}

pub(crate) fn symbol_instance_transform(
    symbol: &Element,
    use_el: &Element,
    base: Transform,
) -> Transform {
    let mut t = base.concat(symbol.local_transform());
    if let Some(vb) = parse_view_box_attr(symbol.attr("viewBox")) {
        if vb.width() > 0.0 && vb.height() > 0.0 {
            let w = parse_attr_length(use_el, "width", vb.width());
            let h = parse_attr_length(use_el, "height", vb.height());
            if w > 0.0 && h > 0.0 {
                t = t
                    .concat(Transform::scale(w / vb.width(), h / vb.height()))
                    .concat(Transform::translate(-vb.min_x, -vb.min_y));
            }
        }
    }
    t
}
