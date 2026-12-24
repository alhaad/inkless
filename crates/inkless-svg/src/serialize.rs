//! SVG serializers supporting Inkscape round-trip, Plain SVG export, and Optimized minified output.

use std::collections::{HashMap, HashSet};

use inkless_geom::Path;

use crate::dom::{fmt_svg_num, parse_number_list, Document, Element, Node};
use crate::style::parse_inline_style;
use crate::xml::{escape_xml_attr, escape_xml_text};

/// Target SVG serialization format.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum SvgFormat {
    /// Preserves all Inkscape/Sodipodi attributes, namespaces, and metadata, pretty-printed.
    Inkscape,
    /// Strips `inkscape:*`, `sodipodi:*`, `xmlns:inkscape`, `xmlns:sodipodi`,
    /// `<sodipodi:namedview>`, and `<metadata>` (matching `inkscape --export-plain-svg`).
    Plain,
    /// Plain SVG + strips unused `<defs>`, minifies whitespace, and rounds path/numeric precision.
    Optimized,
}

impl Document {
    /// Serializes the document to an SVG string in the requested [`SvgFormat`].
    pub fn to_svg_string(&self, format: SvgFormat) -> String {
        let mut out = String::new();
        match format {
            SvgFormat::Inkscape => {
                out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
                write_element(&self.root, format, 0, None, &mut out);
                out.push('\n');
            }
            SvgFormat::Plain => {
                out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
                write_element(&self.root, format, 0, None, &mut out);
                out.push('\n');
            }
            SvgFormat::Optimized => {
                let used_defs = compute_reachable_def_ids(&self.root);
                write_element(&self.root, format, 0, Some(&used_defs), &mut out);
            }
        }
        out
    }
}

fn should_strip_element(elem: &Element, format: SvgFormat) -> bool {
    if format == SvgFormat::Inkscape {
        return false;
    }
    elem.tag == "metadata"
        || elem.tag == "sodipodi:namedview"
        || elem.tag.starts_with("sodipodi:")
        || elem.tag.starts_with("inkscape:")
}

fn should_strip_attr(name: &str, format: SvgFormat) -> bool {
    if format == SvgFormat::Inkscape {
        return false;
    }
    name == "xmlns:inkscape"
        || name == "xmlns:sodipodi"
        || name.starts_with("inkscape:")
        || name.starts_with("sodipodi:")
}

fn format_attr_value(tag: &str, name: &str, val: &str, format: SvgFormat) -> String {
    if format != SvgFormat::Optimized {
        return val.to_string();
    }
    if tag == "path" && name == "d" {
        if let Ok(path) = Path::parse_svg(val) {
            let rounded = path.to_svg_d(2);
            if !rounded.is_empty() {
                return rounded;
            }
        }
        return val.trim().to_string();
    }
    if name == "points" {
        let nums = parse_number_list(val);
        if !nums.is_empty() && nums.len().is_multiple_of(2) {
            let mut out = String::new();
            let (pairs, _) = nums.as_chunks::<2>();
            for (i, &[x, y]) in pairs.iter().enumerate() {
                if i > 0 {
                    out.push(' ');
                }
                out.push_str(&fmt_svg_num(x, 2));
                out.push(',');
                out.push_str(&fmt_svg_num(y, 2));
            }
            return out;
        }
    }
    if name == "viewBox" {
        let nums = parse_number_list(val);
        if nums.len() == 4 {
            return format!(
                "{} {} {} {}",
                fmt_svg_num(nums[0], 3),
                fmt_svg_num(nums[1], 3),
                fmt_svg_num(nums[2], 3),
                fmt_svg_num(nums[3], 3)
            );
        }
    }
    if is_numeric_attr(name) {
        if let Ok(v) = val.trim().parse::<f64>() {
            if v.is_finite() {
                return fmt_svg_num(v, 3);
            }
        }
    }
    val.to_string()
}

fn is_numeric_attr(name: &str) -> bool {
    matches!(
        name,
        "x" | "y"
            | "x1"
            | "y1"
            | "x2"
            | "y2"
            | "cx"
            | "cy"
            | "r"
            | "rx"
            | "ry"
            | "dx"
            | "dy"
            | "width"
            | "height"
            | "stroke-width"
            | "opacity"
            | "fill-opacity"
            | "stroke-opacity"
            | "stop-opacity"
            | "stroke-miterlimit"
            | "stroke-dashoffset"
    )
}

fn write_element(
    elem: &Element,
    format: SvgFormat,
    indent: usize,
    used_defs: Option<&HashSet<String>>,
    out: &mut String,
) {
    if should_strip_element(elem, format) {
        return;
    }

    // Filter children first so we know if <defs> becomes empty in Optimized mode.
    let kept_children: Vec<&Node> = elem
        .children
        .iter()
        .filter(|node| match node {
            Node::Text(t) => !t.is_empty(),
            Node::Element(child) => {
                if should_strip_element(child, format) {
                    return false;
                }
                if elem.tag == "defs" {
                    if let Some(used) = used_defs {
                        return def_subtree_is_used(child, used);
                    }
                }
                if child.tag == "defs" && format == SvgFormat::Optimized {
                    if let Some(used) = used_defs {
                        let any_kept = child.child_elements().any(|c| {
                            !should_strip_element(c, format) && def_subtree_is_used(c, used)
                        });
                        return any_kept;
                    }
                }
                true
            }
        })
        .collect();

    let pretty = format != SvgFormat::Optimized;
    if pretty && indent > 0 {
        for _ in 0..indent {
            out.push_str("  ");
        }
    }

    out.push('<');
    out.push_str(&elem.tag);

    for (k, v) in &elem.attrs {
        if should_strip_attr(k, format) {
            continue;
        }
        let formatted_val = format_attr_value(&elem.tag, k, v, format);
        out.push(' ');
        out.push_str(k);
        out.push_str("=\"");
        out.push_str(&escape_xml_attr(&formatted_val));
        out.push('"');
    }

    if kept_children.is_empty() {
        out.push_str("/>");
        return;
    }

    out.push('>');

    let has_text_child = kept_children.iter().any(|n| matches!(n, Node::Text(_)));
    let inline_children =
        !pretty || has_text_child || matches!(elem.tag.as_str(), "text" | "tspan" | "style");

    if inline_children {
        for child in kept_children {
            match child {
                Node::Text(t) => {
                    if format == SvgFormat::Optimized && elem.tag == "style" {
                        out.push_str(&escape_xml_text(&minify_css(t)));
                    } else {
                        out.push_str(&escape_xml_text(t));
                    }
                }
                Node::Element(el) => {
                    write_element(el, format, 0, used_defs, out);
                }
            }
        }
    } else {
        for child in kept_children {
            out.push('\n');
            if let Node::Element(el) = child {
                write_element(el, format, indent + 1, used_defs, out);
            }
        }
        out.push('\n');
        for _ in 0..indent {
            out.push_str("  ");
        }
    }

    out.push_str("</");
    out.push_str(&elem.tag);
    out.push('>');
}

fn def_subtree_is_used(elem: &Element, used: &HashSet<String>) -> bool {
    if let Some(id) = elem.id() {
        if used.contains(id) {
            return true;
        }
    }
    elem.child_elements().any(|c| def_subtree_is_used(c, used))
}

fn minify_css(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut prev_ws = false;
    for ch in css.chars() {
        if ch.is_ascii_whitespace() {
            if !prev_ws && !out.is_empty() {
                out.push(' ');
                prev_ws = true;
            }
        } else {
            out.push(ch);
            prev_ws = false;
        }
    }
    out.trim().to_string()
}

/// Extracts all `#id` references (`url(#id)`, `href="#id"`, `xlink:href="#id"`) found directly
/// on `elem` (attributes, inline styles, and `<style>` CSS text).
pub(crate) fn extract_element_refs(elem: &Element) -> Vec<String> {
    let mut refs = Vec::new();
    for (k, v) in &elem.attrs {
        if k == "href" || k == "xlink:href" {
            if let Some(id) = v.trim().strip_prefix('#') {
                if !id.is_empty() {
                    refs.push(id.to_string());
                }
            }
        } else if k == "style" {
            for (_, pv) in parse_inline_style(v) {
                extract_url_ids_from_text(&pv, &mut refs);
            }
        } else {
            extract_url_ids_from_text(v, &mut refs);
        }
    }
    if elem.tag == "style" {
        extract_url_ids_from_text(&elem.text_content(), &mut refs);
    }
    refs
}

pub(crate) fn extract_url_ids_from_text(text: &str, out: &mut Vec<String>) {
    let lower = text.to_ascii_lowercase();
    let mut offset = 0;
    while let Some(rel) = lower[offset..].find("url(") {
        let start = offset + rel + 4;
        if let Some(end_rel) = text[start..].find(')') {
            let mut inner = text[start..start + end_rel].trim();
            if (inner.starts_with('"') && inner.ends_with('"') && inner.len() >= 2)
                || (inner.starts_with('\'') && inner.ends_with('\'') && inner.len() >= 2)
            {
                inner = &inner[1..inner.len() - 1];
            }
            if let Some(id) = inner.trim().strip_prefix('#') {
                if !id.is_empty() {
                    out.push(id.to_string());
                }
            }
            offset = start + end_rel + 1;
        } else {
            break;
        }
    }
}

/// Computes all IDs transitively referenced from outside `<defs>`.
pub(crate) fn compute_reachable_def_ids(root: &Element) -> HashSet<String> {
    // 1. Collect references originating outside <defs>.
    let mut queue: Vec<String> = Vec::new();
    collect_non_defs_refs(root, &mut queue);

    // 2. Build an index of id -> &Element across the whole document for transitive traversal.
    let mut by_id: HashMap<&str, &Element> = HashMap::new();
    index_elements_by_id(root, &mut by_id);

    // 3. BFS over referenced elements (e.g., gradient xlink:href -> base gradient, clipPath -> use).
    let mut visited: HashSet<String> = HashSet::new();
    while let Some(id) = queue.pop() {
        if !visited.insert(id.clone()) {
            continue;
        }
        if let Some(&el) = by_id.get(id.as_str()) {
            collect_subtree_refs(el, &mut queue);
        }
    }
    visited
}

fn collect_non_defs_refs(elem: &Element, out: &mut Vec<String>) {
    if elem.tag == "defs" {
        return;
    }
    out.extend(extract_element_refs(elem));
    for child in elem.child_elements() {
        collect_non_defs_refs(child, out);
    }
}

fn collect_subtree_refs(elem: &Element, out: &mut Vec<String>) {
    out.extend(extract_element_refs(elem));
    for child in elem.child_elements() {
        collect_subtree_refs(child, out);
    }
}

fn index_elements_by_id<'a>(elem: &'a Element, map: &mut HashMap<&'a str, &'a Element>) {
    if let Some(id) = elem.id() {
        map.entry(id).or_insert(elem);
    }
    for child in elem.child_elements() {
        index_elements_by_id(child, map);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inkscape_plain_and_optimized_serialization() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg"
            xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape"
            xmlns:sodipodi="http://sodipodi.sourceforge.net/DTD/sodipodi-0.dtd"
            xmlns:xlink="http://www.w3.org/1999/xlink"
            width="200.0000" height="100.0000" viewBox="0 0 200 100">
            <sodipodi:namedview id="namedview1" pagecolor="#ffffff"/>
            <metadata id="metadata1">author info</metadata>
            <defs id="defs1">
                <linearGradient id="baseGrad">
                    <stop offset="0%" stop-color="#ff0000"/>
                    <stop offset="100%" stop-color="#0000ff"/>
                </linearGradient>
                <linearGradient id="usedGrad" xlink:href="#baseGrad"/>
                <linearGradient id="unusedGrad">
                    <stop offset="0%" stop-color="#00ff00"/>
                </linearGradient>
            </defs>
            <g id="layer1" inkscape:groupmode="layer" inkscape:label="Main">
                <path id="p1" d="M 10.123456 20.987654 L 50.000000 60.000000 Z" fill="url(#usedGrad)"/>
            </g>
        </svg>"##;

        let doc = Document::parse(svg).unwrap();

        let inkscape_out = doc.to_svg_string(SvgFormat::Inkscape);
        assert!(inkscape_out.contains("sodipodi:namedview"));
        assert!(inkscape_out.contains("inkscape:groupmode=\"layer\""));
        assert!(inkscape_out.contains("metadata"));
        assert!(inkscape_out.contains("unusedGrad"));

        // Inkscape round-trip re-parses cleanly.
        let reparsed = Document::parse(&inkscape_out).unwrap();
        assert_eq!(reparsed.layers(), vec![("layer1".into(), "Main".into())]);

        let plain_out = doc.to_svg_string(SvgFormat::Plain);
        assert!(!plain_out.contains("sodipodi:"));
        assert!(!plain_out.contains("inkscape:"));
        assert!(!plain_out.contains("xmlns:inkscape"));
        assert!(!plain_out.contains("xmlns:sodipodi"));
        assert!(!plain_out.contains("<metadata"));
        // Plain still keeps defs intact
        assert!(plain_out.contains("unusedGrad"));

        let opt_out = doc.to_svg_string(SvgFormat::Optimized);
        assert!(!opt_out.contains('\n'));
        assert!(!opt_out.contains("unusedGrad"));
        // Transitive baseGrad MUST be kept because usedGrad references it!
        assert!(opt_out.contains("usedGrad"));
        assert!(opt_out.contains("baseGrad"));
        // Path coordinates rounded to 2 decimals
        assert!(
            opt_out.contains("M10.12 20.99 L50 60 Z"),
            "opt_out={opt_out}"
        );
        assert!(opt_out.contains("width=\"200\""));
    }
}
