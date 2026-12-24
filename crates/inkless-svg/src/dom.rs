//! SVG-native, Inkscape-aware DOM, bounding-box query engine, and `<defs>` resolvers.

use std::collections::HashSet;

use inkless_font::TextAnchor;
use inkless_geom::{
    circle_path, ellipse_path, line_path, polygon_path, rect_path, Path, Point, Rect, Transform,
};

use crate::color::Color;
use crate::style::{
    format_inline_style, parse_css_rules, parse_inline_style, parse_svg_length,
    parse_svg_length_with_ref, CssRule, ResolvedStyle, Style,
};
use crate::xml::parse_xml;

/// A DOM child node inside an SVG [`Element`].
#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    Element(Element),
    Text(String),
}

/// An SVG/XML element preserving exact attribute order and namespace prefixes for Inkscape round-trips.
#[derive(Clone, Debug, PartialEq)]
pub struct Element {
    pub tag: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Node>,
}

impl Element {
    /// Creates an empty element with the given tag name.
    pub fn new(tag: impl Into<String>) -> Self {
        Self {
            tag: tag.into(),
            attrs: Vec::new(),
            children: Vec::new(),
        }
    }

    /// Returns the element's `id` attribute, if present.
    pub fn id(&self) -> Option<&str> {
        self.attr("id")
    }

    /// Sets or updates the element's `id` attribute.
    pub fn set_id(&mut self, id: impl Into<String>) {
        self.set_attr("id", id);
    }

    /// Looks up an attribute value by exact name (including namespace prefix if any).
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    /// Sets an attribute value, updating in-place to preserve attribute order or appending if new.
    pub fn set_attr(&mut self, name: impl Into<String>, val: impl Into<String>) {
        let name_str = name.into();
        let val_str = val.into();
        if let Some((_, existing)) = self.attrs.iter_mut().find(|(k, _)| k == &name_str) {
            *existing = val_str;
        } else {
            self.attrs.push((name_str, val_str));
        }
    }

    /// Removes an attribute by name and returns its previous value, if present.
    pub fn remove_attr(&mut self, name: &str) -> Option<String> {
        if let Some(idx) = self.attrs.iter().position(|(k, _)| k == name) {
            Some(self.attrs.remove(idx).1)
        } else {
            None
        }
    }

    /// Returns `true` if the element's `class` attribute contains `cls` as a whitespace-separated token.
    pub fn has_class(&self, cls: &str) -> bool {
        self.attr("class")
            .map(|c| c.split_whitespace().any(|tok| tok == cls))
            .unwrap_or(false)
    }

    /// Reads an SVG presentation property, checking inline `style="..."` first and falling back
    /// to a presentation attribute of the same name.
    pub fn get_style_prop(&self, name: &str) -> Option<String> {
        let target = name.trim().to_ascii_lowercase();
        if let Some(inline) = self.attr("style") {
            for (k, v) in parse_inline_style(inline) {
                if k == target {
                    return Some(v);
                }
            }
        }
        self.attrs
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(&target))
            .map(|(_, v)| v.clone())
    }

    /// Sets an SVG presentation property cleanly, updating inline `style="..."` when present
    /// (and clearing any conflicting presentation attribute) or setting the presentation attribute directly.
    pub fn set_style_prop(&mut self, name: &str, val: &str) {
        let target = name.trim().to_ascii_lowercase();
        let value = val.trim().to_string();
        if let Some(inline) = self.attr("style").map(str::to_string) {
            let mut props = parse_inline_style(&inline);
            if let Some(existing) = props.iter_mut().find(|(k, _)| k == &target) {
                existing.1 = value;
            } else {
                props.push((target.clone(), value));
            }
            self.set_attr("style", format_inline_style(&props));
            // Remove any stale presentation attribute that would be shadowed by inline style.
            self.attrs.retain(|(k, _)| !k.eq_ignore_ascii_case(&target));
        } else {
            self.set_attr(target, value);
        }
    }

    /// Concatenates all text content inside this element and its descendants.
    pub fn text_content(&self) -> String {
        let mut out = String::new();
        self.collect_text(&mut out);
        out
    }

    fn collect_text(&self, out: &mut String) {
        for child in &self.children {
            match child {
                Node::Text(t) => out.push_str(t),
                Node::Element(el) => el.collect_text(out),
            }
        }
    }

    /// Returns `true` if this element is an Inkscape layer (`<g inkscape:groupmode="layer">`).
    pub fn is_inkscape_layer(&self) -> bool {
        self.tag == "g" && self.attr("inkscape:groupmode") == Some("layer")
    }

    /// Returns the element's `inkscape:label` attribute, if set.
    pub fn inkscape_label(&self) -> Option<&str> {
        self.attr("inkscape:label")
    }

    /// Parses this element's `transform` attribute into a 2D [`Transform`] (identity if absent/invalid).
    pub fn local_transform(&self) -> Transform {
        self.attr("transform")
            .and_then(|s| Transform::parse_svg(s).ok())
            .unwrap_or_else(Transform::identity)
    }

    /// Returns the `href` or `xlink:href` attribute value, if present.
    pub fn href(&self) -> Option<&str> {
        self.attr("href").or_else(|| self.attr("xlink:href"))
    }

    /// Appends a child element to `self.children`.
    pub fn push_child(&mut self, child: Element) {
        self.children.push(Node::Element(child));
    }

    /// Iterates over direct child [`Element`]s.
    pub fn child_elements(&self) -> impl Iterator<Item = &Element> {
        self.children.iter().filter_map(|n| match n {
            Node::Element(el) => Some(el),
            Node::Text(_) => None,
        })
    }

    /// Mutably iterates over direct child [`Element`]s.
    pub fn child_elements_mut(&mut self) -> impl Iterator<Item = &mut Element> {
        self.children.iter_mut().filter_map(|n| match n {
            Node::Element(el) => Some(el),
            Node::Text(_) => None,
        })
    }

    /// Computes this element's local [`Style`] applying the SVG cascade:
    /// 1. Presentation attributes (lowest priority)
    /// 2. Matching `<style>` CSS rules ordered by specificity then source order
    /// 3. Inline `style="..."` attribute (highest priority)
    pub fn local_style(&self, css_rules: &[CssRule]) -> Style {
        let mut style = Style::default();

        // 1. Presentation attributes
        for (k, v) in &self.attrs {
            if k != "style" && k != "id" && k != "class" && k != "d" && k != "transform" {
                style.apply_property(k, v);
            }
        }

        // 2. CSS rules from <style>, ordered by (specificity, rule_index)
        let id = self.id();
        let class_attr = self.attr("class");
        let mut matched: Vec<((u32, u32, u32), usize, &Style)> = Vec::new();
        for (idx, rule) in css_rules.iter().enumerate() {
            let best_spec = rule
                .selectors
                .iter()
                .filter(|sel| sel.matches(&self.tag, id, class_attr))
                .map(|sel| sel.specificity())
                .max();
            if let Some(spec) = best_spec {
                matched.push((spec, idx, &rule.style));
            }
        }
        matched.sort_by_key(|(spec, idx, _)| (*spec, *idx));
        for (_, _, rule_style) in matched {
            style.merge_from(rule_style);
        }

        // 3. Inline style="..."
        if let Some(inline) = self.attr("style") {
            let inline_style = Style::from_inline(inline);
            style.merge_from(&inline_style);
        }

        style
    }

    /// Recursively finds the first descendant (or self) with the given `id`.
    pub fn find_by_id(&self, id: &str) -> Option<&Element> {
        if self.id() == Some(id) {
            return Some(self);
        }
        for child in self.child_elements() {
            if let Some(found) = child.find_by_id(id) {
                return Some(found);
            }
        }
        None
    }

    /// Recursively finds a mutable reference to the first descendant (or self) with the given `id`.
    pub fn find_by_id_mut(&mut self, id: &str) -> Option<&mut Element> {
        if self.id() == Some(id) {
            return Some(self);
        }
        for child in self.child_elements_mut() {
            if let Some(found) = child.find_by_id_mut(id) {
                return Some(found);
            }
        }
        None
    }
}

/// Geometry and resolved style snapshot for an SVG element (matching `inkscape --query-all`).
#[derive(Clone, Debug, PartialEq)]
pub struct ElementGeom {
    pub id: String,
    pub tag: String,
    pub geom_bbox: Rect,
    pub visual_bbox: Rect,
    pub world_transform: Transform,
    pub resolved_style: ResolvedStyle,
}

/// A single color stop inside a `<linearGradient>` or `<radialGradient>`.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct GradientStop {
    pub offset: f64,
    pub color: Color,
    pub opacity: f64,
}

/// Coordinate system for SVG gradients (`gradientUnits`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub enum GradientUnits {
    #[default]
    ObjectBoundingBox,
    UserSpaceOnUse,
}

/// Resolved SVG gradient definition (`<linearGradient>` or `<radialGradient>`).
#[derive(Clone, Debug, PartialEq)]
pub enum GradientDef {
    Linear {
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
        units: GradientUnits,
        transform: Transform,
        stops: Vec<GradientStop>,
    },
    Radial {
        cx: f64,
        cy: f64,
        r: f64,
        fx: f64,
        fy: f64,
        units: GradientUnits,
        transform: Transform,
        stops: Vec<GradientStop>,
    },
}

/// A single SVG `<filter>` primitive.
#[derive(Clone, Debug, PartialEq)]
pub enum FilterPrimitive {
    GaussianBlur {
        std_dev_x: f64,
        std_dev_y: f64,
        input: String,
        result: String,
    },
    Offset {
        dx: f64,
        dy: f64,
        input: String,
        result: String,
    },
    DropShadow {
        dx: f64,
        dy: f64,
        std_dev: f64,
        color: Color,
        opacity: f64,
        input: String,
        result: String,
    },
    ColorMatrix {
        values: [f64; 20],
        input: String,
        result: String,
    },
    Flood {
        color: Color,
        opacity: f64,
        result: String,
    },
    Merge {
        inputs: Vec<String>,
        result: String,
    },
    Composite {
        op: String,
        in1: String,
        in2: String,
        result: String,
    },
}

/// Resolved SVG `<filter>` definition.
#[derive(Clone, Debug, PartialEq)]
pub struct FilterDef {
    pub id: String,
    pub primitives: Vec<FilterPrimitive>,
}

/// An SVG document rooted at `<svg>`.
#[derive(Clone, Debug, PartialEq)]
pub struct Document {
    pub root: Element,
}

impl Document {
    /// Creates a new empty SVG document with standard SVG/Inkscape namespaces and canvas dimensions.
    pub fn new(width: f64, height: f64) -> Self {
        let mut root = Element::new("svg");
        root.set_attr("xmlns", "http://www.w3.org/2000/svg");
        root.set_attr(
            "xmlns:inkscape",
            "http://www.inkscape.org/namespaces/inkscape",
        );
        root.set_attr(
            "xmlns:sodipodi",
            "http://sodipodi.sourceforge.net/DTD/sodipodi-0.dtd",
        );
        root.set_attr("xmlns:xlink", "http://www.w3.org/1999/xlink");
        root.set_attr("width", fmt_svg_num(width, 4));
        root.set_attr("height", fmt_svg_num(height, 4));
        root.set_attr(
            "viewBox",
            format!("0 0 {} {}", fmt_svg_num(width, 4), fmt_svg_num(height, 4)),
        );
        Self { root }
    }

    /// Parses an SVG string into a [`Document`].
    pub fn parse(svg: &str) -> Result<Self, String> {
        let root = parse_xml(svg)?;
        let local_tag = root.tag.rsplit(':').next().unwrap_or(&root.tag);
        if local_tag != "svg" {
            return Err(format!(
                "expected root <svg> element, found '<{}>'",
                root.tag
            ));
        }
        Ok(Self { root })
    }

    /// Returns the document canvas width in CSS pixels (96 DPI), falling back to `viewBox` width
    /// or the SVG default `300.0`.
    pub fn width(&self) -> f64 {
        if let Some(raw) = self.root.attr("width") {
            let trimmed = raw.trim();
            if !trimmed.ends_with('%') {
                if let Some(v) = parse_svg_length(trimmed) {
                    if v > 0.0 {
                        return v;
                    }
                }
            }
        }
        if let Some(vb) = parse_view_box_attr(self.root.attr("viewBox")) {
            return vb.width();
        }
        300.0
    }

    /// Returns the document canvas height in CSS pixels (96 DPI), falling back to `viewBox` height
    /// or the SVG default `150.0`.
    pub fn height(&self) -> f64 {
        if let Some(raw) = self.root.attr("height") {
            let trimmed = raw.trim();
            if !trimmed.ends_with('%') {
                if let Some(v) = parse_svg_length(trimmed) {
                    if v > 0.0 {
                        return v;
                    }
                }
            }
        }
        if let Some(vb) = parse_view_box_attr(self.root.attr("viewBox")) {
            return vb.height();
        }
        150.0
    }

    /// Returns the document `viewBox` rectangle, defaulting to `(0, 0, width, height)`.
    pub fn view_box(&self) -> Rect {
        parse_view_box_attr(self.root.attr("viewBox"))
            .unwrap_or_else(|| Rect::from_xywh(0.0, 0.0, self.width(), self.height()))
    }

    /// Updates `width`, `height`, and `viewBox` on the root `<svg>` element.
    pub fn set_canvas(&mut self, width: f64, height: f64, view_box: Rect) {
        self.root.set_attr("width", fmt_svg_num(width, 4));
        self.root.set_attr("height", fmt_svg_num(height, 4));
        self.root.set_attr(
            "viewBox",
            format!(
                "{} {} {} {}",
                fmt_svg_num(view_box.min_x, 4),
                fmt_svg_num(view_box.min_y, 4),
                fmt_svg_num(view_box.width(), 4),
                fmt_svg_num(view_box.height(), 4)
            ),
        );
    }

    /// Finds an element anywhere in the document by its `id` attribute.
    pub fn find_by_id(&self, id: &str) -> Option<&Element> {
        let clean = id.trim().strip_prefix('#').unwrap_or(id.trim());
        self.root.find_by_id(clean)
    }

    /// Mutably finds an element anywhere in the document by its `id` attribute.
    pub fn find_by_id_mut(&mut self, id: &str) -> Option<&mut Element> {
        let clean = id.trim().strip_prefix('#').unwrap_or(id.trim());
        self.root.find_by_id_mut(clean)
    }

    /// Returns all element IDs in document order that have class `cls`.
    pub fn ids_by_class(&self, cls: &str) -> Vec<String> {
        let mut out = Vec::new();
        collect_matching_ids(&self.root, &mut out, |el| el.has_class(cls));
        out
    }

    /// Returns all element IDs in document order with tag name `tag`.
    pub fn ids_by_tag(&self, tag: &str) -> Vec<String> {
        let mut out = Vec::new();
        collect_matching_ids(&self.root, &mut out, |el| el.tag == tag);
        out
    }

    /// Returns all drawable element IDs (excluding `<defs>` and other non-rendering containers).
    pub fn all_drawable_ids(&self) -> Vec<String> {
        let mut out = Vec::new();
        collect_drawable_ids(&self.root, &mut out);
        out
    }

    /// Generates the next unused unique ID of the form `{prefix}1`, `{prefix}2`, ...
    pub fn next_unique_id(&self, prefix: &str) -> String {
        let mut used = HashSet::new();
        collect_all_ids(&self.root, &mut used);
        let mut n = 1usize;
        loop {
            let candidate = format!("{prefix}{n}");
            if !used.contains(&candidate) {
                return candidate;
            }
            n += 1;
        }
    }

    /// Removes the first element with the given `id` (cannot remove the root `<svg>`).
    pub fn remove_by_id(&mut self, id: &str) -> bool {
        let clean = id.trim().strip_prefix('#').unwrap_or(id.trim());
        remove_child_by_id(&mut self.root, clean)
    }

    /// Returns a mutable reference to the root `<defs>` element, creating and inserting it first if missing.
    pub fn ensure_defs_mut(&mut self) -> &mut Element {
        let existing_idx = self.root.children.iter().position(|n| match n {
            Node::Element(el) => el.tag == "defs",
            Node::Text(_) => false,
        });
        let idx = match existing_idx {
            Some(i) => i,
            None => {
                self.root
                    .children
                    .insert(0, Node::Element(Element::new("defs")));
                0
            }
        };
        match &mut self.root.children[idx] {
            Node::Element(el) => el,
            Node::Text(_) => unreachable!(),
        }
    }

    /// Lists all Inkscape layers (`<g inkscape:groupmode="layer">`) as `(id, label)` pairs.
    pub fn layers(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        collect_layers(&self.root, &mut out);
        out
    }

    /// Collects and parses all CSS rules from `<style>` elements in document order.
    pub fn css_rules(&self) -> Vec<CssRule> {
        let mut rules = Vec::new();
        collect_css_rules(&self.root, &mut rules);
        rules
    }

    /// Computes geometry, world transforms, and resolved styles for all visible drawable elements
    /// and groups in document user coordinates (matching `inkscape --query-all`).
    pub fn query_all(&self) -> Vec<ElementGeom> {
        let css_rules = self.css_rules();
        let root_local = self.root.local_style(&css_rules);
        let root_resolved = ResolvedStyle::default().resolve_child(&root_local);
        if root_resolved.display_none {
            return Vec::new();
        }
        let root_transform = self.root.local_transform();
        let mut out = Vec::new();
        let mut use_stack = Vec::new();

        for child in self.root.child_elements() {
            self.visit_query(
                child,
                &css_rules,
                &root_resolved,
                root_transform,
                &mut use_stack,
                &mut out,
            );
        }
        out
    }

    /// Queries the resolved geometry and style for a specific element `id`.
    pub fn query_id(&self, id: &str) -> Option<ElementGeom> {
        let clean = id.trim().strip_prefix('#').unwrap_or(id.trim());
        self.query_all().into_iter().find(|g| g.id == clean)
    }

    /// Computes the union of all visible drawable elements' visual bounding boxes.
    pub fn drawing_bbox(&self) -> Rect {
        let mut bbox = Rect::empty();
        for geom in self.query_all() {
            if !geom.visual_bbox.is_empty() {
                bbox = bbox.union(geom.visual_bbox);
            }
        }
        bbox
    }

    fn visit_query<'a>(
        &'a self,
        elem: &'a Element,
        css_rules: &[CssRule],
        parent_style: &ResolvedStyle,
        parent_transform: Transform,
        use_stack: &mut Vec<&'a str>,
        out: &mut Vec<ElementGeom>,
    ) -> (Rect, Rect) {
        if is_non_rendering_tag(&elem.tag) {
            return (Rect::empty(), Rect::empty());
        }

        let local_style = elem.local_style(css_rules);
        let resolved = parent_style.resolve_child(&local_style);
        if resolved.display_none {
            return (Rect::empty(), Rect::empty());
        }

        let world_transform = parent_transform.concat(elem.local_transform());

        match elem.tag.as_str() {
            "g" | "a" | "svg" => {
                let extra = if elem.tag == "svg" {
                    nested_svg_transform(elem)
                } else {
                    Transform::identity()
                };
                let group_transform = world_transform.concat(extra);
                let insert_idx = out.len();
                let mut g_geom = Rect::empty();
                let mut g_vis = Rect::empty();

                for child in elem.child_elements() {
                    let (cg, cv) = self.visit_query(
                        child,
                        css_rules,
                        &resolved,
                        group_transform,
                        use_stack,
                        out,
                    );
                    g_geom = g_geom.union(cg);
                    g_vis = g_vis.union(cv);
                }

                if elem.id().is_some() || !g_geom.is_empty() {
                    out.insert(
                        insert_idx,
                        ElementGeom {
                            id: elem.id().unwrap_or("").to_string(),
                            tag: elem.tag.clone(),
                            geom_bbox: g_geom,
                            visual_bbox: g_vis,
                            world_transform: group_transform,
                            resolved_style: resolved,
                        },
                    );
                }
                (g_geom, g_vis)
            }
            "use" => {
                if resolved.visibility_hidden {
                    return (Rect::empty(), Rect::empty());
                }
                let (geom_bbox, visual_bbox, use_transform) = self.measure_use_element(
                    elem,
                    css_rules,
                    &resolved,
                    world_transform,
                    use_stack,
                );
                if !geom_bbox.is_empty() || elem.id().is_some() {
                    out.push(ElementGeom {
                        id: elem.id().unwrap_or("").to_string(),
                        tag: elem.tag.clone(),
                        geom_bbox,
                        visual_bbox,
                        world_transform: use_transform,
                        resolved_style: resolved,
                    });
                }
                (geom_bbox, visual_bbox)
            }
            "rect" | "circle" | "ellipse" | "line" | "polyline" | "polygon" | "path" | "text"
            | "image" => {
                if resolved.visibility_hidden {
                    return (Rect::empty(), Rect::empty());
                }
                let (geom_bbox, visual_bbox) =
                    measure_leaf_element(elem, &resolved, world_transform);
                out.push(ElementGeom {
                    id: elem.id().unwrap_or("").to_string(),
                    tag: elem.tag.clone(),
                    geom_bbox,
                    visual_bbox,
                    world_transform,
                    resolved_style: resolved,
                });
                (geom_bbox, visual_bbox)
            }
            _ => (Rect::empty(), Rect::empty()),
        }
    }

    fn measure_use_element<'a>(
        &'a self,
        elem: &'a Element,
        css_rules: &[CssRule],
        resolved: &ResolvedStyle,
        world_transform: Transform,
        use_stack: &mut Vec<&'a str>,
    ) -> (Rect, Rect, Transform) {
        let ux = parse_attr_length(elem, "x", 0.0);
        let uy = parse_attr_length(elem, "y", 0.0);
        let use_transform = world_transform.concat(Transform::translate(ux, uy));

        let Some(href) = elem.href() else {
            return (Rect::empty(), Rect::empty(), use_transform);
        };
        let target_id = href.trim().strip_prefix('#').unwrap_or(href.trim());
        if target_id.is_empty() || use_stack.contains(&target_id) {
            return (Rect::empty(), Rect::empty(), use_transform);
        }
        let Some(target) = self.find_by_id(target_id) else {
            return (Rect::empty(), Rect::empty(), use_transform);
        };

        use_stack.push(target_id);
        let (gb, vb) = if target.tag == "symbol" {
            let sym_transform = symbol_instance_transform(target, elem, use_transform);
            let sym_style = resolved.resolve_child(&target.local_style(css_rules));
            let mut acc_g = Rect::empty();
            let mut acc_v = Rect::empty();
            for child in target.child_elements() {
                let mut scratch = Vec::new();
                let (cg, cv) = self.visit_query(
                    child,
                    css_rules,
                    &sym_style,
                    sym_transform,
                    use_stack,
                    &mut scratch,
                );
                acc_g = acc_g.union(cg);
                acc_v = acc_v.union(cv);
            }
            (acc_g, acc_v)
        } else {
            let mut scratch = Vec::new();
            self.visit_query(
                target,
                css_rules,
                resolved,
                use_transform,
                use_stack,
                &mut scratch,
            )
        };
        use_stack.pop();

        (gb, vb, use_transform)
    }

    /// Resolves a `<linearGradient>` or `<radialGradient>` by ID (with `href`/`xlink:href` inheritance).
    pub fn resolve_gradient(&self, id: &str) -> Option<GradientDef> {
        let clean = id.trim().strip_prefix('#').unwrap_or(id.trim());
        let elem = self.find_by_id(clean)?;
        if elem.tag != "linearGradient" && elem.tag != "radialGradient" {
            return None;
        }

        // Collect inheritance chain from most-specific (child) to base template (parent).
        let mut chain: Vec<&Element> = Vec::new();
        let mut visited = HashSet::new();
        let mut current = Some(elem);
        while let Some(el) = current {
            if let Some(cid) = el.id() {
                if !visited.insert(cid) {
                    break;
                }
            }
            chain.push(el);
            current = el
                .href()
                .and_then(|h| h.trim().strip_prefix('#'))
                .and_then(|ref_id| self.find_by_id(ref_id))
                .filter(|target| target.tag == "linearGradient" || target.tag == "radialGradient");
        }

        let find_attr = |name: &str| -> Option<&str> { chain.iter().find_map(|el| el.attr(name)) };

        let units = match find_attr("gradientUnits") {
            Some("userSpaceOnUse") => GradientUnits::UserSpaceOnUse,
            _ => GradientUnits::ObjectBoundingBox,
        };

        let transform = find_attr("gradientTransform")
            .and_then(|s| Transform::parse_svg(s).ok())
            .unwrap_or_else(Transform::identity);

        // First gradient in the chain that owns <stop> children supplies the stops.
        let stops = chain
            .iter()
            .find_map(|el| {
                let s = parse_gradient_stops(el);
                if s.is_empty() {
                    None
                } else {
                    Some(s)
                }
            })
            .unwrap_or_default();

        match elem.tag.as_str() {
            "linearGradient" => {
                let x1 = parse_grad_coord(find_attr("x1"), units, 0.0);
                let y1 = parse_grad_coord(find_attr("y1"), units, 0.0);
                let x2 = parse_grad_coord(find_attr("x2"), units, 1.0);
                let y2 = parse_grad_coord(find_attr("y2"), units, 0.0);
                Some(GradientDef::Linear {
                    x1,
                    y1,
                    x2,
                    y2,
                    units,
                    transform,
                    stops,
                })
            }
            "radialGradient" => {
                let cx = parse_grad_coord(find_attr("cx"), units, 0.5);
                let cy = parse_grad_coord(find_attr("cy"), units, 0.5);
                let r = parse_grad_coord(find_attr("r"), units, 0.5);
                let fx = parse_grad_coord(find_attr("fx"), units, cx);
                let fy = parse_grad_coord(find_attr("fy"), units, cy);
                Some(GradientDef::Radial {
                    cx,
                    cy,
                    r,
                    fx,
                    fy,
                    units,
                    transform,
                    stops,
                })
            }
            _ => None,
        }
    }

    /// Resolves a `<filter>` element by ID into structured [`FilterPrimitive`]s.
    pub fn resolve_filter(&self, id: &str) -> Option<FilterDef> {
        let clean = id.trim().strip_prefix('#').unwrap_or(id.trim());
        let elem = self.find_by_id(clean)?;
        if elem.tag != "filter" {
            return None;
        }

        let mut primitives = Vec::new();
        for child in elem.child_elements() {
            let input = child.attr("in").unwrap_or("").to_string();
            let result = child.attr("result").unwrap_or("").to_string();
            match child.tag.as_str() {
                "feGaussianBlur" => {
                    let (sx, sy) = parse_std_deviation(child.attr("stdDeviation").unwrap_or("0"));
                    primitives.push(FilterPrimitive::GaussianBlur {
                        std_dev_x: sx,
                        std_dev_y: sy,
                        input,
                        result,
                    });
                }
                "feOffset" => {
                    let dx = parse_attr_f64(child, "dx", 0.0);
                    let dy = parse_attr_f64(child, "dy", 0.0);
                    primitives.push(FilterPrimitive::Offset {
                        dx,
                        dy,
                        input,
                        result,
                    });
                }
                "feDropShadow" => {
                    let dx = parse_attr_f64(child, "dx", 2.0);
                    let dy = parse_attr_f64(child, "dy", 2.0);
                    let (sx, _) = parse_std_deviation(child.attr("stdDeviation").unwrap_or("2"));
                    let color = child
                        .get_style_prop("flood-color")
                        .and_then(|s| Color::parse(&s))
                        .unwrap_or(Color::BLACK);
                    let opacity = child
                        .get_style_prop("flood-opacity")
                        .and_then(|s| s.parse::<f64>().ok())
                        .unwrap_or(1.0)
                        .clamp(0.0, 1.0);
                    primitives.push(FilterPrimitive::DropShadow {
                        dx,
                        dy,
                        std_dev: sx,
                        color,
                        opacity,
                        input,
                        result,
                    });
                }
                "feColorMatrix" => {
                    let values = parse_color_matrix(child);
                    primitives.push(FilterPrimitive::ColorMatrix {
                        values,
                        input,
                        result,
                    });
                }
                "feFlood" => {
                    let color = child
                        .get_style_prop("flood-color")
                        .and_then(|s| Color::parse(&s))
                        .unwrap_or(Color::BLACK);
                    let opacity = child
                        .get_style_prop("flood-opacity")
                        .and_then(|s| s.parse::<f64>().ok())
                        .unwrap_or(1.0)
                        .clamp(0.0, 1.0);
                    primitives.push(FilterPrimitive::Flood {
                        color,
                        opacity,
                        result,
                    });
                }
                "feMerge" => {
                    let inputs: Vec<String> = child
                        .child_elements()
                        .filter(|n| n.tag == "feMergeNode")
                        .map(|n| n.attr("in").unwrap_or("").to_string())
                        .collect();
                    primitives.push(FilterPrimitive::Merge { inputs, result });
                }
                "feComposite" => {
                    let op = child.attr("operator").unwrap_or("over").to_string();
                    let in2 = child.attr("in2").unwrap_or("").to_string();
                    primitives.push(FilterPrimitive::Composite {
                        op,
                        in1: input,
                        in2,
                        result,
                    });
                }
                _ => {}
            }
        }

        Some(FilterDef {
            id: clean.to_string(),
            primitives,
        })
    }

    /// Resolves a `<clipPath>` element by ID into a list of transformed [`Path`] shapes.
    pub fn resolve_clip_paths(&self, id: &str) -> Vec<Path> {
        let clean = id.trim().strip_prefix('#').unwrap_or(id.trim());
        let Some(clip_el) = self.find_by_id(clean) else {
            return Vec::new();
        };
        if clip_el.tag != "clipPath" {
            return Vec::new();
        }
        let css_rules = self.css_rules();
        let clip_t = clip_el.local_transform();
        let default_style = ResolvedStyle::default();
        let mut paths = Vec::new();
        let mut visited = Vec::new();
        self.collect_clip_children(
            clip_el,
            clip_t,
            &css_rules,
            &default_style,
            &mut visited,
            &mut paths,
        );
        paths
    }

    fn collect_clip_children<'a>(
        &'a self,
        parent: &'a Element,
        acc_transform: Transform,
        css_rules: &[CssRule],
        parent_style: &ResolvedStyle,
        visited: &mut Vec<&'a str>,
        out: &mut Vec<Path>,
    ) {
        for child in parent.child_elements() {
            let local_t = acc_transform.concat(child.local_transform());
            let style = parent_style.resolve_child(&child.local_style(css_rules));
            if child.tag == "use" {
                let ux = parse_attr_length(child, "x", 0.0);
                let uy = parse_attr_length(child, "y", 0.0);
                let use_t = local_t.concat(Transform::translate(ux, uy));
                if let Some(href) = child.href() {
                    let tid = href.trim().strip_prefix('#').unwrap_or(href.trim());
                    if !tid.is_empty() && !visited.contains(&tid) {
                        if let Some(target) = self.find_by_id(tid) {
                            visited.push(tid);
                            let t_style = style.resolve_child(&target.local_style(css_rules));
                            let t_transform = use_t.concat(target.local_transform());
                            if let Some(p) = element_to_path(target, &t_style) {
                                if !p.is_empty() {
                                    out.push(p.transform(t_transform));
                                }
                            } else {
                                self.collect_clip_children(
                                    target,
                                    t_transform,
                                    css_rules,
                                    &t_style,
                                    visited,
                                    out,
                                );
                            }
                            visited.pop();
                        }
                    }
                }
            } else if let Some(p) = element_to_path(child, &style) {
                if !p.is_empty() {
                    out.push(p.transform(local_t));
                }
            }
        }
    }
}

/// Converts a geometric or `<text>` SVG element into a local-space [`Path`].
///
/// Supports `<rect>`, `<circle>`, `<ellipse>`, `<line>`, `<polyline>`, `<polygon>`, `<path>`,
/// and `<text>` (outlined via `inkless_font::text_to_svg_path_d`, including `<tspan>` children).
pub fn element_to_path(elem: &Element, resolved_style: &ResolvedStyle) -> Option<Path> {
    match elem.tag.as_str() {
        "rect" => {
            let x = parse_attr_length(elem, "x", 0.0);
            let y = parse_attr_length(elem, "y", 0.0);
            let w = parse_attr_length(elem, "width", 0.0);
            let h = parse_attr_length(elem, "height", 0.0);
            let rx_opt = elem.attr("rx").and_then(parse_svg_length);
            let ry_opt = elem.attr("ry").and_then(parse_svg_length);
            let (rx, ry) = match (rx_opt, ry_opt) {
                (Some(rx), Some(ry)) => (rx.max(0.0), ry.max(0.0)),
                (Some(rx), None) => (rx.max(0.0), rx.max(0.0)),
                (None, Some(ry)) => (ry.max(0.0), ry.max(0.0)),
                (None, None) => (0.0, 0.0),
            };
            Some(rect_path(x, y, w, h, rx, ry))
        }
        "circle" => {
            let cx = parse_attr_length(elem, "cx", 0.0);
            let cy = parse_attr_length(elem, "cy", 0.0);
            let r = parse_attr_length(elem, "r", 0.0);
            Some(circle_path(cx, cy, r))
        }
        "ellipse" => {
            let cx = parse_attr_length(elem, "cx", 0.0);
            let cy = parse_attr_length(elem, "cy", 0.0);
            let rx = parse_attr_length(elem, "rx", 0.0);
            let ry = parse_attr_length(elem, "ry", 0.0);
            Some(ellipse_path(cx, cy, rx, ry))
        }
        "line" => {
            let x1 = parse_attr_length(elem, "x1", 0.0);
            let y1 = parse_attr_length(elem, "y1", 0.0);
            let x2 = parse_attr_length(elem, "x2", 0.0);
            let y2 = parse_attr_length(elem, "y2", 0.0);
            Some(line_path(x1, y1, x2, y2))
        }
        "polyline" | "polygon" => {
            let pts = elem
                .attr("points")
                .map(parse_points_list)
                .unwrap_or_default();
            Some(polygon_path(&pts, elem.tag == "polygon"))
        }
        "path" => {
            let d = elem.attr("d").unwrap_or("");
            if d.trim().is_empty() {
                Some(Path::new())
            } else {
                Path::parse_svg(d).ok()
            }
        }
        "text" => Some(text_element_to_path(elem, resolved_style)),
        _ => None,
    }
}

/// A single laid-out text run produced from an SVG `<text>` element and its `<tspan>` children.
#[derive(Clone, Debug)]
pub struct PositionedTextRun {
    /// Text string to draw for this run.
    pub text: String,
    /// Horizontal origin in local element coordinates.
    pub x: f64,
    /// Baseline Y coordinate in local element coordinates.
    pub y: f64,
    /// Horizontal text anchor to use when laying out this run.
    pub anchor: TextAnchor,
    /// Effective resolved style (including per-`<tspan>` overrides).
    pub style: ResolvedStyle,
}

/// Resolves an SVG `<text>` element (including inline `<tspan>` children) into positioned runs.
///
/// Follows W3C SVG text-chunk anchoring: contiguous inline text and `<tspan>` runs without an
/// explicit `x` reset are measured together as one chunk so `text-anchor="middle"` and `"end"`
/// align subscripts, superscripts, and styled inline spans cleanly.
pub fn layout_text_runs(
    elem: &Element,
    resolved: &ResolvedStyle,
    css_rules: &[CssRule],
) -> Vec<PositionedTextRun> {
    let base_x = parse_attr_length_with_fs(elem, "x", 0.0, resolved.font_size);
    let base_y = parse_attr_length_with_fs(elem, "y", 0.0, resolved.font_size);
    let base_dx = parse_attr_length_with_fs(elem, "dx", 0.0, resolved.font_size);
    let base_dy = parse_attr_length_with_fs(elem, "dy", 0.0, resolved.font_size);

    let has_tspan = elem.child_elements().any(|c| c.tag == "tspan");
    if !has_tspan {
        let content = elem.text_content();
        if content.is_empty() {
            return Vec::new();
        }
        return vec![PositionedTextRun {
            text: content,
            x: base_x + base_dx,
            y: base_y + base_dy,
            anchor: resolved.text_anchor,
            style: resolved.clone(),
        }];
    }

    struct PendingRun {
        text: String,
        rel_x: f64,
        y: f64,
        style: ResolvedStyle,
    }

    let mut out = Vec::new();
    let mut chunk_origin_x = base_x + base_dx;
    let mut chunk_anchor = resolved.text_anchor;
    let mut chunk_adv = 0.0_f64;
    let mut cur_y = base_y + base_dy;
    let mut pending: Vec<PendingRun> = Vec::new();

    let flush_chunk = |out: &mut Vec<PositionedTextRun>,
                       pending: &mut Vec<PendingRun>,
                       origin_x: f64,
                       adv: f64,
                       anchor: TextAnchor| {
        if pending.is_empty() {
            return;
        }
        let shift = match anchor {
            TextAnchor::Start => 0.0,
            TextAnchor::Middle => -0.5 * adv,
            TextAnchor::End => -adv,
        };
        for run in pending.drain(..) {
            out.push(PositionedTextRun {
                text: run.text,
                x: origin_x + shift + run.rel_x,
                y: run.y,
                anchor: TextAnchor::Start,
                style: run.style,
            });
        }
    };

    for child in &elem.children {
        match child {
            Node::Text(t) => {
                if t.is_empty() || (t.trim().is_empty() && t.contains('\n')) {
                    continue;
                }
                let m = inkless_font::measure_text_with_family(
                    t,
                    resolved.font_size,
                    0.0,
                    0.0,
                    TextAnchor::Start,
                    resolved.letter_spacing,
                    resolved.font_family,
                );
                pending.push(PendingRun {
                    text: t.clone(),
                    rel_x: chunk_adv,
                    y: cur_y,
                    style: resolved.clone(),
                });
                chunk_adv += m.width;
            }
            Node::Element(span) if span.tag == "tspan" => {
                let span_style = resolved.resolve_child(&span.local_style(css_rules));
                if let Some(sx) = span
                    .attr("x")
                    .and_then(|s| parse_svg_length_with_ref(s, 100.0, span_style.font_size))
                {
                    flush_chunk(
                        &mut out,
                        &mut pending,
                        chunk_origin_x,
                        chunk_adv,
                        chunk_anchor,
                    );
                    chunk_origin_x = sx;
                    chunk_adv = 0.0;
                    chunk_anchor = span_style.text_anchor;
                }
                if let Some(sy) = span
                    .attr("y")
                    .and_then(|s| parse_svg_length_with_ref(s, 100.0, span_style.font_size))
                {
                    cur_y = sy;
                }
                chunk_adv += parse_attr_length_with_fs(span, "dx", 0.0, span_style.font_size);
                cur_y += parse_attr_length_with_fs(span, "dy", 0.0, span_style.font_size);

                let content = span.text_content();
                if !content.is_empty() {
                    let m = inkless_font::measure_text_with_family(
                        &content,
                        span_style.font_size,
                        0.0,
                        0.0,
                        TextAnchor::Start,
                        span_style.letter_spacing,
                        span_style.font_family,
                    );
                    pending.push(PendingRun {
                        text: content,
                        rel_x: chunk_adv,
                        y: cur_y,
                        style: span_style,
                    });
                    chunk_adv += m.width;
                }
            }
            _ => {}
        }
    }

    flush_chunk(
        &mut out,
        &mut pending,
        chunk_origin_x,
        chunk_adv,
        chunk_anchor,
    );
    out
}

fn text_element_to_path(elem: &Element, resolved: &ResolvedStyle) -> Path {
    let runs = layout_text_runs(elem, resolved, &[]);
    let mut combined = Path::new();
    for run in runs {
        let d = inkless_font::text_to_svg_path_d_with_family(
            &run.text,
            run.style.font_size,
            run.x,
            run.y,
            run.anchor,
            run.style.font_weight_bold,
            run.style.font_style_italic,
            run.style.letter_spacing,
            run.style.font_family,
        );
        if let Ok(p) = Path::parse_svg(&d) {
            combined.append(&p);
        }
    }
    combined
}

fn measure_leaf_element(
    elem: &Element,
    resolved: &ResolvedStyle,
    world_transform: Transform,
) -> (Rect, Rect) {
    let local_path = if elem.tag == "image" {
        let x = parse_attr_length(elem, "x", 0.0);
        let y = parse_attr_length(elem, "y", 0.0);
        let w = parse_attr_length(elem, "width", 0.0);
        let h = parse_attr_length(elem, "height", 0.0);
        Some(rect_path(x, y, w, h, 0.0, 0.0))
    } else {
        element_to_path(elem, resolved)
    };

    let Some(path) = local_path else {
        return (Rect::empty(), Rect::empty());
    };
    if path.is_empty() {
        return (Rect::empty(), Rect::empty());
    }

    let world_path = path.transform(world_transform);
    let geom_bbox = world_path.bbox();
    if geom_bbox.is_empty() {
        return (Rect::empty(), Rect::empty());
    }

    let visual_bbox = if resolved.has_visible_stroke() {
        // Account for affine scaling in the stroke width expansion.
        let sx = world_transform.a.hypot(world_transform.b);
        let sy = world_transform.c.hypot(world_transform.d);
        let hx = 0.5 * resolved.stroke_width * sx;
        let hy = 0.5 * resolved.stroke_width * sy;
        Rect::new(
            geom_bbox.min_x - hx,
            geom_bbox.min_y - hy,
            geom_bbox.max_x + hx,
            geom_bbox.max_y + hy,
        )
    } else {
        geom_bbox
    };

    (geom_bbox, visual_bbox)
}

fn nested_svg_transform(elem: &Element) -> Transform {
    let x = parse_attr_length(elem, "x", 0.0);
    let y = parse_attr_length(elem, "y", 0.0);
    let mut t = Transform::translate(x, y);
    if let Some(vb) = parse_view_box_attr(elem.attr("viewBox")) {
        if vb.width() > 0.0 && vb.height() > 0.0 {
            let w = parse_attr_length(elem, "width", vb.width());
            let h = parse_attr_length(elem, "height", vb.height());
            if w > 0.0 && h > 0.0 {
                let sx = w / vb.width();
                let sy = h / vb.height();
                t = t
                    .concat(Transform::scale(sx, sy))
                    .concat(Transform::translate(-vb.min_x, -vb.min_y));
            }
        }
    }
    t
}

fn symbol_instance_transform(symbol: &Element, use_el: &Element, base: Transform) -> Transform {
    let mut t = base.concat(symbol.local_transform());
    if let Some(vb) = parse_view_box_attr(symbol.attr("viewBox")) {
        if vb.width() > 0.0 && vb.height() > 0.0 {
            let w = parse_attr_length(use_el, "width", vb.width());
            let h = parse_attr_length(use_el, "height", vb.height());
            if w > 0.0 && h > 0.0 {
                let sx = w / vb.width();
                let sy = h / vb.height();
                t = t
                    .concat(Transform::scale(sx, sy))
                    .concat(Transform::translate(-vb.min_x, -vb.min_y));
            }
        }
    }
    t
}

pub(crate) fn is_non_rendering_tag(tag: &str) -> bool {
    matches!(
        tag,
        "defs"
            | "clipPath"
            | "mask"
            | "marker"
            | "symbol"
            | "pattern"
            | "filter"
            | "linearGradient"
            | "radialGradient"
            | "stop"
            | "style"
            | "metadata"
            | "title"
            | "desc"
            | "sodipodi:namedview"
    ) || tag.starts_with("sodipodi:")
        || tag.starts_with("inkscape:")
}

pub(crate) fn is_drawable_tag(tag: &str) -> bool {
    matches!(
        tag,
        "rect"
            | "circle"
            | "ellipse"
            | "line"
            | "polyline"
            | "polygon"
            | "path"
            | "text"
            | "use"
            | "image"
    )
}

fn collect_matching_ids<F: Fn(&Element) -> bool>(el: &Element, out: &mut Vec<String>, pred: F) {
    collect_matching_ids_inner(el, out, &pred);
}

fn collect_matching_ids_inner<F: Fn(&Element) -> bool>(
    el: &Element,
    out: &mut Vec<String>,
    pred: &F,
) {
    if pred(el) {
        if let Some(id) = el.id() {
            out.push(id.to_string());
        }
    }
    for child in el.child_elements() {
        collect_matching_ids_inner(child, out, pred);
    }
}

fn collect_drawable_ids(el: &Element, out: &mut Vec<String>) {
    if is_non_rendering_tag(&el.tag) {
        return;
    }
    if is_drawable_tag(&el.tag) {
        if let Some(id) = el.id() {
            out.push(id.to_string());
        }
    }
    for child in el.child_elements() {
        collect_drawable_ids(child, out);
    }
}

fn collect_all_ids(el: &Element, out: &mut HashSet<String>) {
    if let Some(id) = el.id() {
        out.insert(id.to_string());
    }
    for child in el.child_elements() {
        collect_all_ids(child, out);
    }
}

fn remove_child_by_id(parent: &mut Element, id: &str) -> bool {
    if let Some(idx) = parent.children.iter().position(|n| match n {
        Node::Element(el) => el.id() == Some(id),
        Node::Text(_) => false,
    }) {
        parent.children.remove(idx);
        return true;
    }
    for child in parent.child_elements_mut() {
        if remove_child_by_id(child, id) {
            return true;
        }
    }
    false
}

fn collect_layers(el: &Element, out: &mut Vec<(String, String)>) {
    if el.is_inkscape_layer() {
        let id = el.id().unwrap_or("").to_string();
        let label = el.inkscape_label().unwrap_or(&id).to_string();
        out.push((id, label));
    }
    for child in el.child_elements() {
        collect_layers(child, out);
    }
}

fn collect_css_rules(el: &Element, out: &mut Vec<CssRule>) {
    if el.tag == "style" {
        out.extend(parse_css_rules(&el.text_content()));
    }
    for child in el.child_elements() {
        collect_css_rules(child, out);
    }
}

fn parse_view_box_attr(attr: Option<&str>) -> Option<Rect> {
    let raw = attr?;
    let nums = parse_number_list(raw);
    if nums.len() != 4 || nums[2] < 0.0 || nums[3] < 0.0 {
        return None;
    }
    Some(Rect::from_xywh(nums[0], nums[1], nums[2], nums[3]))
}

pub(crate) fn parse_number_list(s: &str) -> Vec<f64> {
    let mut out = Vec::new();
    let bytes = s.as_bytes();
    let len = bytes.len();
    let mut i = 0;

    while i < len {
        while i < len && (bytes[i].is_ascii_whitespace() || bytes[i] == b',') {
            i += 1;
        }
        if i >= len {
            break;
        }
        let start = i;
        if bytes[i] == b'+' || bytes[i] == b'-' {
            i += 1;
        }
        let mut has_digits = false;
        while i < len && bytes[i].is_ascii_digit() {
            has_digits = true;
            i += 1;
        }
        if i < len && bytes[i] == b'.' {
            i += 1;
            while i < len && bytes[i].is_ascii_digit() {
                has_digits = true;
                i += 1;
            }
        }
        if !has_digits {
            // Skip unexpected token so malformed input doesn't loop forever.
            i += 1;
            continue;
        }
        if i < len && (bytes[i] == b'e' || bytes[i] == b'E') {
            let exp_start = i;
            i += 1;
            if i < len && (bytes[i] == b'+' || bytes[i] == b'-') {
                i += 1;
            }
            let mut exp_digits = false;
            while i < len && bytes[i].is_ascii_digit() {
                exp_digits = true;
                i += 1;
            }
            if !exp_digits {
                i = exp_start;
            }
        }
        if let Ok(v) = s[start..i].parse::<f64>() {
            if v.is_finite() {
                out.push(v);
            }
        }
    }
    out
}

fn parse_points_list(s: &str) -> Vec<Point> {
    let nums = parse_number_list(s);
    let (pairs, _) = nums.as_chunks::<2>();
    pairs.iter().map(|&[x, y]| Point::new(x, y)).collect()
}

fn parse_attr_length(elem: &Element, name: &str, default: f64) -> f64 {
    elem.attr(name)
        .and_then(parse_svg_length)
        .unwrap_or(default)
}

fn parse_attr_length_with_fs(elem: &Element, name: &str, default: f64, font_size: f64) -> f64 {
    elem.attr(name)
        .and_then(|s| parse_svg_length_with_ref(s, 100.0, font_size))
        .unwrap_or(default)
}

fn parse_attr_f64(elem: &Element, name: &str, default: f64) -> f64 {
    elem.attr(name)
        .and_then(|s| s.trim().parse::<f64>().ok())
        .filter(|v| v.is_finite())
        .unwrap_or(default)
}

fn parse_grad_coord(attr: Option<&str>, units: GradientUnits, default: f64) -> f64 {
    let Some(raw) = attr else {
        return default;
    };
    let s = raw.trim();
    if let Some(pct) = s.strip_suffix('%') {
        if let Ok(v) = pct.trim().parse::<f64>() {
            if v.is_finite() {
                return v / 100.0;
            }
        }
        return default;
    }
    match units {
        GradientUnits::ObjectBoundingBox => s
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
            .unwrap_or(default),
        GradientUnits::UserSpaceOnUse => parse_svg_length(s).unwrap_or(default),
    }
}

fn parse_gradient_stops(grad: &Element) -> Vec<GradientStop> {
    let mut stops = Vec::new();
    for child in grad.child_elements() {
        if child.tag != "stop" {
            continue;
        }
        let offset = child
            .attr("offset")
            .and_then(|raw| {
                let s = raw.trim();
                if let Some(pct) = s.strip_suffix('%') {
                    pct.trim().parse::<f64>().ok().map(|v| v / 100.0)
                } else {
                    s.parse::<f64>().ok()
                }
            })
            .filter(|v| v.is_finite())
            .unwrap_or(0.0)
            .clamp(0.0, 1.0);
        let color = child
            .get_style_prop("stop-color")
            .and_then(|s| Color::parse(&s))
            .unwrap_or(Color::BLACK);
        let opacity = child
            .get_style_prop("stop-opacity")
            .and_then(|s| {
                let trimmed = s.trim();
                if let Some(pct) = trimmed.strip_suffix('%') {
                    pct.trim().parse::<f64>().ok().map(|v| v / 100.0)
                } else {
                    trimmed.parse::<f64>().ok()
                }
            })
            .filter(|v| v.is_finite())
            .unwrap_or(1.0)
            .clamp(0.0, 1.0);
        stops.push(GradientStop {
            offset,
            color,
            opacity,
        });
    }
    stops
}

fn parse_std_deviation(s: &str) -> (f64, f64) {
    let nums = parse_number_list(s);
    match nums.as_slice() {
        [x] => (x.max(0.0), x.max(0.0)),
        [x, y, ..] => (x.max(0.0), y.max(0.0)),
        _ => (0.0, 0.0),
    }
}

fn parse_color_matrix(elem: &Element) -> [f64; 20] {
    let identity: [f64; 20] = [
        1.0, 0.0, 0.0, 0.0, 0.0, //
        0.0, 1.0, 0.0, 0.0, 0.0, //
        0.0, 0.0, 1.0, 0.0, 0.0, //
        0.0, 0.0, 0.0, 1.0, 0.0,
    ];
    let kind = elem.attr("type").unwrap_or("matrix").trim();
    let vals = elem
        .attr("values")
        .map(parse_number_list)
        .unwrap_or_default();

    match kind {
        "matrix" => {
            if vals.len() >= 20 {
                let mut m = [0.0; 20];
                m.copy_from_slice(&vals[..20]);
                m
            } else {
                identity
            }
        }
        "saturate" => {
            let s = vals.first().copied().unwrap_or(1.0);
            [
                0.213 + 0.787 * s,
                0.715 - 0.715 * s,
                0.072 - 0.072 * s,
                0.0,
                0.0,
                0.213 - 0.213 * s,
                0.715 + 0.285 * s,
                0.072 - 0.072 * s,
                0.0,
                0.0,
                0.213 - 0.213 * s,
                0.715 - 0.715 * s,
                0.072 + 0.928 * s,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                1.0,
                0.0,
            ]
        }
        "hueRotate" => {
            let deg = vals.first().copied().unwrap_or(0.0);
            let (sin, cos) = deg.to_radians().sin_cos();
            [
                0.213 + cos * 0.787 - sin * 0.213,
                0.715 - cos * 0.715 - sin * 0.715,
                0.072 - cos * 0.072 + sin * 0.928,
                0.0,
                0.0,
                0.213 - cos * 0.213 + sin * 0.143,
                0.715 + cos * 0.285 + sin * 0.140,
                0.072 - cos * 0.072 - sin * 0.283,
                0.0,
                0.0,
                0.213 - cos * 0.213 - sin * 0.787,
                0.715 - cos * 0.715 + sin * 0.715,
                0.072 + cos * 0.928 + sin * 0.072,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                1.0,
                0.0,
            ]
        }
        "luminanceToAlpha" => [
            0.0, 0.0, 0.0, 0.0, 0.0, //
            0.0, 0.0, 0.0, 0.0, 0.0, //
            0.0, 0.0, 0.0, 0.0, 0.0, //
            0.2125, 0.7154, 0.0721, 0.0, 0.0,
        ],
        _ => identity,
    }
}

pub(crate) fn fmt_svg_num(v: f64, precision: usize) -> String {
    if !v.is_finite() {
        return "0".to_string();
    }
    let formatted = format!("{v:.precision$}");
    let trimmed = if formatted.contains('.') {
        formatted.trim_end_matches('0').trim_end_matches('.')
    } else {
        formatted.as_str()
    };
    if trimmed == "-0" || trimmed.is_empty() {
        "0".to_string()
    } else {
        trimmed.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::Paint;

    #[test]
    fn canvas_units_layers_and_ids() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg"
            xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape"
            width="210mm" height="297mm" viewBox="0 0 210 297">
            <g id="layer1" inkscape:groupmode="layer" inkscape:label="Background">
                <rect id="rect1" class="card bg" x="0" y="0" width="210" height="297"/>
            </g>
            <g id="layer2" inkscape:groupmode="layer" inkscape:label="Foreground">
                <circle id="circle1" class="card" cx="100" cy="100" r="20"/>
            </g>
        </svg>"#;

        let mut doc = Document::parse(svg).unwrap();
        // 210mm at 96 DPI = 210 * 96 / 25.4 ≈ 793.700787
        assert!((doc.width() - (210.0 * 96.0 / 25.4)).abs() < 1e-6);
        assert!((doc.height() - (297.0 * 96.0 / 25.4)).abs() < 1e-6);
        assert_eq!(doc.view_box(), Rect::from_xywh(0.0, 0.0, 210.0, 297.0));

        assert_eq!(
            doc.layers(),
            vec![
                ("layer1".to_string(), "Background".to_string()),
                ("layer2".to_string(), "Foreground".to_string())
            ]
        );
        assert_eq!(doc.ids_by_class("card"), vec!["rect1", "circle1"]);
        assert_eq!(doc.ids_by_tag("circle"), vec!["circle1"]);
        assert_eq!(doc.all_drawable_ids(), vec!["rect1", "circle1"]);
        assert_eq!(doc.next_unique_id("rect"), "rect2");

        doc.ensure_defs_mut()
            .push_child(Element::new("linearGradient"));
        assert_eq!(doc.ids_by_tag("defs").len(), 0); // defs has no id
        assert!(doc.root.child_elements().any(|e| e.tag == "defs"));

        assert!(doc.remove_by_id("circle1"));
        assert!(doc.find_by_id("circle1").is_none());
        assert!(!doc.remove_by_id("nonexistent"));
    }

    #[test]
    fn query_all_nested_transforms_css_cascade_and_use() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="400" height="400" viewBox="0 0 400 400">
            <style>
                rect { fill: #ff0000; stroke: #000000; stroke-width: 4; }
                .special { fill: #00ff00; }
                #r1 { stroke-width: 10; }
            </style>
            <defs>
                <rect id="proto" x="0" y="0" width="20" height="10" fill="blue"/>
            </defs>
            <g id="g1" transform="translate(100, 50)">
                <rect id="r1" class="special" x="10" y="20" width="40" height="30" style="fill:#0000ff"/>
                <use id="u1" href="#proto" x="5" y="15"/>
            </g>
            <g id="hidden_g" display="none">
                <rect id="r_hidden" x="0" y="0" width="999" height="999"/>
            </g>
        </svg>"##;

        let doc = Document::parse(svg).unwrap();
        let items = doc.query_all();
        assert!(items.iter().all(|g| g.id != "r_hidden" && g.id != "proto"));

        let r1 = doc.query_id("r1").expect("r1 queried");
        // Inline style overrides .special and rect CSS rules; #r1 overrides rect stroke-width.
        assert_eq!(r1.resolved_style.fill, Paint::Color(Color::BLUE));
        assert_eq!(r1.resolved_style.stroke_width, 10.0);
        // World geom bbox: translate(100, 50) applied to [10..50, 20..50] => [110..150, 70..100]
        assert!(r1
            .geom_bbox
            .approx_eq(Rect::new(110.0, 70.0, 150.0, 100.0), 1e-9));
        // Visual bbox expands by half stroke_width = 5.0
        assert!(r1
            .visual_bbox
            .approx_eq(Rect::new(105.0, 65.0, 155.0, 105.0), 1e-9));

        let u1 = doc.query_id("u1").expect("u1 queried");
        // proto [0..20, 0..10] translated by g1(100,50) + use(5,15) => [105..125, 65..75]
        assert!(u1
            .geom_bbox
            .approx_eq(Rect::new(105.0, 65.0, 125.0, 75.0), 1e-9));

        let g1 = doc.query_id("g1").expect("g1 queried");
        assert!(g1
            .geom_bbox
            .approx_eq(Rect::new(105.0, 65.0, 150.0, 100.0), 1e-9));

        let drawing = doc.drawing_bbox();
        assert!(drawing.approx_eq(g1.visual_bbox, 1e-9));
    }

    #[test]
    fn gradient_filter_and_clip_path_resolution() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="200" height="200">
            <defs>
                <linearGradient id="baseGrad">
                    <stop offset="0%" stop-color="#ff0000" stop-opacity="1"/>
                    <stop offset="100%" style="stop-color:#0000ff;stop-opacity:0.5"/>
                </linearGradient>
                <linearGradient id="derivedGrad" xlink:href="#baseGrad" x1="0%" y1="0%" x2="100%" y2="100%" gradientTransform="rotate(45)"/>
                <filter id="shadow1">
                    <feGaussianBlur in="SourceAlpha" stdDeviation="3" result="blur"/>
                    <feOffset in="blur" dx="2" dy="4" result="offsetBlur"/>
                    <feDropShadow dx="1" dy="2" stdDeviation="2.5" flood-color="#112233" flood-opacity="0.6"/>
                    <feMerge>
                        <feMergeNode in="offsetBlur"/>
                        <feMergeNode in="SourceGraphic"/>
                    </feMerge>
                </filter>
                <clipPath id="clip1">
                    <circle cx="50" cy="50" r="25" transform="translate(10, 0)"/>
                </clipPath>
            </defs>
        </svg>"##;

        let doc = Document::parse(svg).unwrap();
        let grad = doc.resolve_gradient("derivedGrad").expect("gradient");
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
                assert_eq!(units, GradientUnits::ObjectBoundingBox);
                assert!((x1 - 0.0).abs() < 1e-9 && (y1 - 0.0).abs() < 1e-9);
                assert!((x2 - 1.0).abs() < 1e-9 && (y2 - 1.0).abs() < 1e-9);
                assert!(transform.approx_eq(Transform::rotate_deg(45.0), 1e-9));
                assert_eq!(stops.len(), 2);
                assert_eq!(stops[0].color, Color::RED);
                assert_eq!(stops[1].color, Color::BLUE);
                assert!((stops[1].opacity - 0.5).abs() < 1e-9);
            }
            _ => panic!("expected linear gradient"),
        }

        let filter = doc.resolve_filter("shadow1").expect("filter");
        assert_eq!(filter.primitives.len(), 4);
        assert!(matches!(
            filter.primitives[0],
            FilterPrimitive::GaussianBlur { std_dev_x, std_dev_y, .. } if (std_dev_x - 3.0).abs() < 1e-9 && (std_dev_y - 3.0).abs() < 1e-9
        ));
        assert!(matches!(
            &filter.primitives[3],
            FilterPrimitive::Merge { inputs, .. } if inputs == &["offsetBlur", "SourceGraphic"]
        ));

        let clips = doc.resolve_clip_paths("clip1");
        assert_eq!(clips.len(), 1);
        assert!(clips[0]
            .bbox()
            .approx_eq(Rect::new(35.0, 25.0, 85.0, 75.0), 1e-6));
    }
}
