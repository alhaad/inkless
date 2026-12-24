//! Pure-Rust Vector PDF 1.4 exporter for `inkless`.
//!
//! Emits a valid `%PDF-1.4` binary document with catalog, page tree, `MediaBox` (converting
//! 96 DPI CSS pixels to 72 pt/in PDF points via `0.75 * px`), Y-axis flip from SVG Y-down
//! to PDF Y-up, `ExtGState` alpha opacity (`ca`/`CA`), exact vector path operators
//! (`m`, `l`, `c`, `h`, `f`, `f*`, `S`, `B`, `B*`), RGB color (`rg`/`RG`), line width (`w`),
//! line cap (`J`), line join (`j`), miter limit (`M`), dash pattern (`d`), clip paths (`W n`),
//! and strict 20-byte `xref` offsets + `trailer` + `startxref` + `%%EOF`.

use std::collections::HashMap;
use std::fmt::Write as FmtWrite;

use inkless_geom::{LineCap, LineJoin, Path, PathCmd, Point, Transform};
use inkless_svg::{
    element_to_path, parse_svg_length_with_ref, Color, CssRule, Document, Element, FillRule,
    GradientDef, Node, Paint, ResolvedStyle,
};

use crate::raster::{
    compute_viewport, is_non_rendering_tag, nested_svg_transform, outlined_text_path,
    parse_attr_length, parse_attr_length_with_fs, sample_stops, symbol_instance_transform,
    RenderOptions,
};

/// Conversion factor from CSS pixels (96 DPI) to PDF points (72 pt/in).
const PX_TO_PT: f64 = 72.0 / 96.0;

/// Renders an SVG [`Document`] into a pure-vector PDF 1.4 byte stream.
pub fn render_pdf(doc: &Document, opts: &RenderOptions) -> Result<Vec<u8>, String> {
    let vp = compute_viewport(doc, opts)?;
    let page_w_pt = (vp.width as f64) * PX_TO_PT;
    let page_h_pt = (vp.height as f64) * PX_TO_PT;

    // Map viewport pixel space (Y-down) -> PDF point space (Y-up).
    let px_to_pdf = Transform::new(PX_TO_PT, 0.0, 0.0, -PX_TO_PT, 0.0, page_h_pt);
    let doc_to_pdf = px_to_pdf.concat(vp.transform);

    let mut content = String::with_capacity(4096);
    let mut gstates = ExtGStateTable::new();

    // Optional background rectangle covering the page.
    if let Some(bg) = opts.background {
        if bg.a > 0 {
            let gs_name = gstates.intern((bg.a as f64) / 255.0, 1.0);
            let _ = writeln!(
                content,
                "q /{gs_name} gs {} {} {} rg 0 0 {} {} re f Q",
                fmt_ch(bg.r),
                fmt_ch(bg.g),
                fmt_ch(bg.b),
                fmt_pt(page_w_pt),
                fmt_pt(page_h_pt),
            );
        }
    }

    let css_rules = doc.css_rules();
    let root_local = doc.root.local_style(&css_rules);
    let root_resolved = ResolvedStyle::default().resolve_child(&root_local);

    if !root_resolved.display_none {
        let root_transform = doc_to_pdf.concat(doc.root.local_transform());
        let filter_id = if opts.export_id_only {
            opts.export_id
                .as_deref()
                .map(|s| s.trim().strip_prefix('#').unwrap_or(s.trim()))
        } else {
            None
        };

        let mut writer = PdfStreamWriter {
            doc,
            css_rules: &css_rules,
            opts,
            only_target_id: filter_id,
            use_stack: Vec::new(),
            gstates: &mut gstates,
            out: &mut content,
        };

        for child in doc.root.child_elements() {
            writer.emit_element(child, &root_resolved, root_transform, filter_id.is_none());
        }
    }

    Ok(assemble_pdf(
        page_w_pt,
        page_h_pt,
        content.as_bytes(),
        &gstates,
    ))
}

struct ExtGStateTable {
    entries: Vec<(f64, f64)>,
    index: HashMap<(u16, u16), usize>,
}

impl ExtGStateTable {
    fn new() -> Self {
        Self {
            entries: Vec::new(),
            index: HashMap::new(),
        }
    }

    fn intern(&mut self, fill_alpha: f64, stroke_alpha: f64) -> String {
        let fa = fill_alpha.clamp(0.0, 1.0);
        let sa = stroke_alpha.clamp(0.0, 1.0);
        let key = ((fa * 1000.0).round() as u16, (sa * 1000.0).round() as u16);
        let idx = *self.index.entry(key).or_insert_with(|| {
            let id = self.entries.len();
            self.entries
                .push(((key.0 as f64) / 1000.0, (key.1 as f64) / 1000.0));
            id
        });
        format!("GS{idx}")
    }
}

struct PdfStreamWriter<'a> {
    doc: &'a Document,
    css_rules: &'a [CssRule],
    opts: &'a RenderOptions,
    only_target_id: Option<&'a str>,
    use_stack: Vec<&'a str>,
    gstates: &'a mut ExtGStateTable,
    out: &'a mut String,
}

impl<'a> PdfStreamWriter<'a> {
    fn emit_element(
        &mut self,
        elem: &'a Element,
        parent_style: &ResolvedStyle,
        parent_transform: Transform,
        in_target: bool,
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

        if !now_in_target {
            if let Some(tid) = self.only_target_id {
                if elem.find_by_id(tid).is_none() {
                    return;
                }
            }
        }

        let world_transform = parent_transform.concat(elem.local_transform());

        // Apply optional clip path via PDF `q ... W n ... Q`
        let has_clip = if !self.opts.wireframe {
            if let Some(ref cid) = resolved.clip_path {
                let clip_paths = self.doc.resolve_clip_paths(cid);
                if !clip_paths.is_empty() {
                    let _ = writeln!(self.out, "q");
                    for cp in &clip_paths {
                        let pdf_cp = cp.transform(world_transform);
                        write_pdf_path(&pdf_cp, self.out);
                    }
                    let _ = writeln!(self.out, "W n");
                    true
                } else {
                    false
                }
            } else {
                false
            }
        } else {
            false
        };

        match elem.tag.as_str() {
            "g" | "a" | "svg" => {
                let extra = if elem.tag == "svg" {
                    nested_svg_transform(elem)
                } else {
                    Transform::identity()
                };
                let group_transform = world_transform.concat(extra);
                for child in elem.child_elements() {
                    self.emit_element(child, &resolved, group_transform, now_in_target);
                }
            }
            "use" => {
                if now_in_target && !resolved.visibility_hidden {
                    self.emit_use(elem, &resolved, world_transform);
                }
            }
            "text" => {
                if now_in_target && !resolved.visibility_hidden {
                    self.emit_text(elem, &resolved, world_transform);
                }
            }
            "rect" | "circle" | "ellipse" | "line" | "polyline" | "polygon" | "path"
                if now_in_target && !resolved.visibility_hidden =>
            {
                if let Some(local_path) = element_to_path(elem, &resolved) {
                    if !local_path.is_empty() {
                        self.emit_shape_path(&local_path, &resolved, world_transform);
                    }
                }
            }
            _ => {}
        }

        if has_clip {
            let _ = writeln!(self.out, "Q");
        }
    }

    fn emit_use(
        &mut self,
        elem: &'a Element,
        resolved: &ResolvedStyle,
        world_transform: Transform,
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
        if ref_elem.tag == "symbol" {
            let sym_transform = symbol_instance_transform(ref_elem, elem, use_transform);
            let sym_style = resolved.resolve_child(&ref_elem.local_style(self.css_rules));
            for child in ref_elem.child_elements() {
                self.emit_element(child, &sym_style, sym_transform, true);
            }
        } else {
            self.emit_element(ref_elem, resolved, use_transform, true);
        }
        self.use_stack.pop();
    }

    fn emit_text(
        &mut self,
        elem: &'a Element,
        resolved: &ResolvedStyle,
        world_transform: Transform,
    ) {
        let has_tspan = elem.child_elements().any(|c| c.tag == "tspan");
        if !has_tspan {
            let base_x = parse_attr_length_with_fs(elem, "x", 0.0, resolved.font_size);
            let base_y = parse_attr_length_with_fs(elem, "y", 0.0, resolved.font_size);
            let base_dx = parse_attr_length_with_fs(elem, "dx", 0.0, resolved.font_size);
            let base_dy = parse_attr_length_with_fs(elem, "dy", 0.0, resolved.font_size);
            let path = outlined_text_path(
                &elem.text_content(),
                resolved.font_size,
                base_x + base_dx,
                base_y + base_dy,
                resolved.text_anchor,
                resolved.font_weight_bold,
                resolved.font_style_italic,
                resolved.letter_spacing,
            );
            if !path.is_empty() {
                self.emit_shape_path(&path, resolved, world_transform);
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
                            self.emit_shape_path(&path, resolved, world_transform);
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
                            self.emit_shape_path(&path, &span_style, world_transform);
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

    fn emit_shape_path(
        &mut self,
        local_path: &Path,
        resolved: &ResolvedStyle,
        world_transform: Transform,
    ) {
        let pdf_path = local_path.transform(world_transform);
        if pdf_path.is_empty() {
            return;
        }

        if self.opts.wireframe {
            let _ = writeln!(self.out, "q 0.1137 0.3059 0.8471 RG 0.9 w");
            write_pdf_path(&pdf_path, self.out);
            let _ = writeln!(self.out, "S Q");
            return;
        }

        let fill_color = self.resolve_pdf_color(&resolved.fill, resolved);
        let stroke_color = if resolved.has_visible_stroke() {
            self.resolve_pdf_color(&resolved.stroke, resolved)
        } else {
            None
        };

        let fill_alpha = fill_color
            .map(|c| (c.a as f64 / 255.0) * resolved.fill_opacity * resolved.effective_opacity)
            .unwrap_or(0.0)
            .clamp(0.0, 1.0);
        let stroke_alpha = stroke_color
            .map(|c| (c.a as f64 / 255.0) * resolved.stroke_opacity * resolved.effective_opacity)
            .unwrap_or(0.0)
            .clamp(0.0, 1.0);

        let do_fill = fill_color.is_some() && fill_alpha > 0.0;
        let do_stroke = stroke_color.is_some() && stroke_alpha > 0.0;
        if !do_fill && !do_stroke {
            return;
        }

        let _ = writeln!(self.out, "q");

        if fill_alpha < 0.999 || stroke_alpha < 0.999 {
            let gs = self.gstates.intern(
                if do_fill { fill_alpha } else { 1.0 },
                if do_stroke { stroke_alpha } else { 1.0 },
            );
            let _ = writeln!(self.out, "/{gs} gs");
        }

        if let (true, Some(fc)) = (do_fill, fill_color) {
            let _ = writeln!(
                self.out,
                "{} {} {} rg",
                fmt_ch(fc.r),
                fmt_ch(fc.g),
                fmt_ch(fc.b)
            );
        }

        if let (true, Some(sc)) = (do_stroke, stroke_color) {
            let scale = 0.5
                * (world_transform.a.hypot(world_transform.b)
                    + world_transform.c.hypot(world_transform.d));
            let width_pt = (resolved.stroke_width * scale).max(0.01);
            let cap_id = match resolved.stroke_linecap {
                LineCap::Butt => 0,
                LineCap::Round => 1,
                LineCap::Square => 2,
            };
            let join_id = match resolved.stroke_linejoin {
                LineJoin::Miter => 0,
                LineJoin::Round => 1,
                LineJoin::Bevel => 2,
            };
            let _ = writeln!(
                self.out,
                "{} {} {} RG {} w {cap_id} J {join_id} j {} M",
                fmt_ch(sc.r),
                fmt_ch(sc.g),
                fmt_ch(sc.b),
                fmt_pt(width_pt),
                fmt_pt(resolved.stroke_miterlimit.max(1.0)),
            );

            if !resolved.stroke_dasharray.is_empty() {
                let _ = write!(self.out, "[");
                for (i, &d) in resolved.stroke_dasharray.iter().enumerate() {
                    if i > 0 {
                        let _ = write!(self.out, " ");
                    }
                    let _ = write!(self.out, "{}", fmt_pt((d * scale).max(0.0)));
                }
                let _ = writeln!(
                    self.out,
                    "] {} d",
                    fmt_pt(resolved.stroke_dashoffset * scale)
                );
            }
        }

        write_pdf_path(&pdf_path, self.out);

        let paint_op = match (do_fill, do_stroke, resolved.fill_rule) {
            (true, true, FillRule::NonZero) => "B",
            (true, true, FillRule::EvenOdd) => "B*",
            (true, false, FillRule::NonZero) => "f",
            (true, false, FillRule::EvenOdd) => "f*",
            (false, true, _) => "S",
            (false, false, _) => "n",
        };
        let _ = writeln!(self.out, "{paint_op} Q");
    }

    fn resolve_pdf_color(&self, paint: &Paint, resolved: &ResolvedStyle) -> Option<Color> {
        match paint {
            Paint::None => None,
            Paint::Color(c) => Some(*c),
            Paint::CurrentColor => Some(resolved.color),
            Paint::Url(id) => {
                // Representative midpoint stop color for vector PDF paint servers.
                let grad = self.doc.resolve_gradient(id)?;
                let stops = match &grad {
                    GradientDef::Linear { stops, .. } | GradientDef::Radial { stops, .. } => stops,
                };
                if stops.is_empty() {
                    None
                } else {
                    Some(sample_stops(stops, 0.5, 1.0))
                }
            }
        }
    }
}

fn write_pdf_path(path: &Path, out: &mut String) {
    let mut curr = Point::ZERO;
    let mut start = Point::ZERO;
    for &cmd in &path.cmds {
        match cmd {
            PathCmd::MoveTo(p) => {
                let _ = writeln!(out, "{} {} m", fmt_pt(p.x), fmt_pt(p.y));
                curr = p;
                start = p;
            }
            PathCmd::LineTo(p) => {
                let _ = writeln!(out, "{} {} l", fmt_pt(p.x), fmt_pt(p.y));
                curr = p;
            }
            PathCmd::QuadTo(c, p) => {
                // Exact degree elevation from quadratic to cubic Bezier.
                let c1 = curr + (c - curr) * (2.0 / 3.0);
                let c2 = p + (c - p) * (2.0 / 3.0);
                let _ = writeln!(
                    out,
                    "{} {} {} {} {} {} c",
                    fmt_pt(c1.x),
                    fmt_pt(c1.y),
                    fmt_pt(c2.x),
                    fmt_pt(c2.y),
                    fmt_pt(p.x),
                    fmt_pt(p.y),
                );
                curr = p;
            }
            PathCmd::CubicTo(c1, c2, p) => {
                let _ = writeln!(
                    out,
                    "{} {} {} {} {} {} c",
                    fmt_pt(c1.x),
                    fmt_pt(c1.y),
                    fmt_pt(c2.x),
                    fmt_pt(c2.y),
                    fmt_pt(p.x),
                    fmt_pt(p.y),
                );
                curr = p;
            }
            PathCmd::Close => {
                let _ = writeln!(out, "h");
                curr = start;
            }
        }
    }
}

fn assemble_pdf(
    page_w_pt: f64,
    page_h_pt: f64,
    stream_bytes: &[u8],
    gstates: &ExtGStateTable,
) -> Vec<u8> {
    let mut pdf = Vec::with_capacity(1024 + stream_bytes.len());
    // Binary PDF 1.4 header
    pdf.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");

    let mut offsets: Vec<usize> = Vec::new();
    let push_obj = |pdf: &mut Vec<u8>, offsets: &mut Vec<usize>, id: usize, body: &[u8]| {
        offsets.push(pdf.len());
        pdf.extend_from_slice(format!("{id} 0 obj\n").as_bytes());
        pdf.extend_from_slice(body);
        pdf.extend_from_slice(b"\nendobj\n");
    };

    // Object 1: Catalog
    push_obj(
        &mut pdf,
        &mut offsets,
        1,
        b"<< /Type /Catalog /Pages 2 0 R >>",
    );

    // Object 2: Pages
    push_obj(
        &mut pdf,
        &mut offsets,
        2,
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
    );

    // Build ExtGState resource dict referencing objects 5..(5 + n)
    let mut resources = String::from("<<");
    if !gstates.entries.is_empty() {
        resources.push_str(" /ExtGState <<");
        for i in 0..gstates.entries.len() {
            let _ = write!(resources, " /GS{i} {} 0 R", 5 + i);
        }
        resources.push_str(" >>");
    }
    resources.push_str(" >>");

    // Object 3: Page
    let page_dict = format!(
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources {} /Contents 4 0 R >>",
        fmt_pt(page_w_pt),
        fmt_pt(page_h_pt),
        resources,
    );
    push_obj(&mut pdf, &mut offsets, 3, page_dict.as_bytes());

    // Object 4: Content Stream
    let mut stream_obj = Vec::with_capacity(stream_bytes.len() + 64);
    stream_obj
        .extend_from_slice(format!("<< /Length {} >>\nstream\n", stream_bytes.len()).as_bytes());
    stream_obj.extend_from_slice(stream_bytes);
    stream_obj.extend_from_slice(b"\nendstream");
    push_obj(&mut pdf, &mut offsets, 4, &stream_obj);

    // Objects 5..: ExtGState entries
    for (i, &(ca, cap_ca)) in gstates.entries.iter().enumerate() {
        let gs_dict = format!(
            "<< /Type /ExtGState /ca {} /CA {} >>",
            fmt_pt(ca),
            fmt_pt(cap_ca)
        );
        push_obj(&mut pdf, &mut offsets, 5 + i, gs_dict.as_bytes());
    }

    // Strict 20-byte xref table entries
    let xref_offset = pdf.len();
    let total_objs = offsets.len() + 1;
    pdf.extend_from_slice(format!("xref\n0 {total_objs}\n").as_bytes());
    pdf.extend_from_slice(b"0000000000 65535 f \n");
    for &off in &offsets {
        pdf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }

    // Trailer + startxref + %%EOF
    pdf.extend_from_slice(
        format!("trailer\n<< /Size {total_objs} /Root 1 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n")
            .as_bytes(),
    );

    pdf
}

fn fmt_ch(c: u8) -> String {
    fmt_pt((c as f64) / 255.0)
}

fn fmt_pt(v: f64) -> String {
    if !v.is_finite() || v.abs() < 1e-9 {
        return "0".to_string();
    }
    let s = format!("{v:.4}");
    let trimmed = s.trim_end_matches('0').trim_end_matches('.');
    if trimmed == "-0" {
        "0".to_string()
    } else {
        trimmed.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pdf_structure_mediabox_paths_and_xref_offsets() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100" viewBox="0 0 200 100">
            <rect id="r1" x="10" y="20" width="80" height="40" fill="#ff0000" fill-opacity="0.5"
                  stroke="#0000ff" stroke-width="2" stroke-linecap="round" stroke-linejoin="bevel"
                  stroke-dasharray="4 2"/>
            <circle id="c1" cx="150" cy="50" r="25" fill="#00aa00"/>
        </svg>"##;
        let doc = Document::parse(svg).unwrap();
        let bytes = render_pdf(&doc, &RenderOptions::default()).unwrap();
        let text = String::from_utf8_lossy(&bytes);

        assert!(bytes.starts_with(b"%PDF-1.4\n"));
        assert!(text.contains("/MediaBox [0 0 150 75]"), "PDF was:\n{text}");
        assert!(text.contains("/ExtGState"));
        assert!(text.contains("/ca 0.5"));
        assert!(text.contains("1 J 2 j"));
        assert!(text.contains("[3 1.5] 0 d"));
        assert!(text.contains(" m\n"));
        assert!(text.contains(" c\n"));
        assert!(text.contains("h\n"));
        assert!(text.ends_with("%%EOF\n"));

        // Verify startxref points directly to "xref\n" and every xref entry points to "{id} 0 obj"
        let startxref_marker = b"startxref\n";
        let startxref_idx = bytes
            .windows(startxref_marker.len())
            .rposition(|w| w == startxref_marker)
            .unwrap();
        let after = std::str::from_utf8(&bytes[startxref_idx + startxref_marker.len()..]).unwrap();
        let xref_pos: usize = after.lines().next().unwrap().trim().parse().unwrap();
        assert_eq!(&bytes[xref_pos..xref_pos + 5], b"xref\n");

        let trailer_marker = b"trailer\n";
        let trailer_idx = bytes
            .windows(trailer_marker.len())
            .rposition(|w| w == trailer_marker)
            .unwrap();
        let xref_section = std::str::from_utf8(&bytes[xref_pos..trailer_idx]).unwrap();
        let lines: Vec<&str> = xref_section.lines().collect();
        // lines[0] = "xref", lines[1] = "0 N", lines[2] = free entry, lines[3..] = obj 1..
        assert!(lines.len() >= 7);
        for (idx, line) in lines.iter().skip(3).enumerate() {
            assert_eq!(
                line.len(),
                19,
                "xref entry should be 19 chars before \\n: {line:?}"
            );
            let obj_id = idx + 1;
            let off: usize = line[0..10].parse().unwrap();
            let prefix = format!("{obj_id} 0 obj");
            assert!(
                bytes[off..].starts_with(prefix.as_bytes()),
                "xref offset {off} for obj {obj_id} did not match"
            );
        }
    }
}
