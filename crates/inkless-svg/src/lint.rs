//! Deterministic spatial and visual SVG linter (`OUT_OF_VIEWBOX`, `TEXT_OVERLAP`, `LOW_CONTRAST`,
//! `DEGENERATE_SHAPE`, `BROKEN_REF`, `UNREFERENCED_DEF`, `DUPLICATE_ID`).

use std::collections::{HashMap, HashSet};

use inkless_geom::Rect;

use crate::color::Color;
use crate::dom::{is_drawable_tag, Document, Element, ElementGeom};
use crate::serialize::{compute_reachable_def_ids, extract_element_refs};

/// Severity classification for a [`LintIssue`].
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum LintSeverity {
    Error,
    Warning,
    Info,
}

/// A deterministic diagnostic reported by [`Document::lint`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LintIssue {
    pub code: String,
    pub severity: LintSeverity,
    pub element_id: Option<String>,
    pub message: String,
}

impl Document {
    /// Runs all deterministic spatial, accessibility, and structural lint checks on the document.
    pub fn lint(&self) -> Vec<LintIssue> {
        let mut issues = Vec::new();

        // 1. Collect all IDs and detect DUPLICATE_ID.
        let mut id_counts: HashMap<String, usize> = HashMap::new();
        check_duplicate_ids(&self.root, &mut id_counts, &mut issues);
        let all_ids: HashSet<&str> = id_counts.keys().map(String::as_str).collect();

        // 2. Check BROKEN_REF across the entire document.
        check_broken_refs(&self.root, &all_ids, &mut issues);

        // 3. Check UNREFERENCED_DEF inside <defs>.
        let reachable_defs = compute_reachable_def_ids(&self.root);
        check_unreferenced_defs(&self.root, &reachable_defs, &mut issues);

        // 4. Spatial & visual checks on queried visible elements.
        let queried = self.query_all();
        let view_box = self.view_box();
        let canvas_bg = detect_canvas_background(&self.root);

        let leaves: Vec<&ElementGeom> =
            queried.iter().filter(|g| is_drawable_tag(&g.tag)).collect();

        // 4a. OUT_OF_VIEWBOX & DEGENERATE_SHAPE
        for geom in &leaves {
            check_degenerate(self, geom, &mut issues);
            check_out_of_viewbox(geom, view_box, &mut issues);
        }

        // 4b. TEXT_OVERLAP
        let texts: Vec<(usize, &ElementGeom)> = leaves
            .iter()
            .enumerate()
            .filter(|(_, g)| g.tag == "text" && !g.geom_bbox.is_empty())
            .map(|(i, &g)| (i, g))
            .collect();

        for a_idx in 0..texts.len() {
            for b_idx in (a_idx + 1)..texts.len() {
                let a = texts[a_idx].1;
                let b = texts[b_idx].1;
                if let Some((ow, oh)) = rect_strict_overlap(a.geom_bbox, b.geom_bbox) {
                    if ow > 1e-3 && oh > 1e-3 {
                        let id_a = if a.id.is_empty() { "<text>" } else { &a.id };
                        let id_b = if b.id.is_empty() { "<text>" } else { &b.id };
                        issues.push(LintIssue {
                            code: "TEXT_OVERLAP".to_string(),
                            severity: LintSeverity::Warning,
                            element_id: non_empty_id(&b.id).or_else(|| non_empty_id(&a.id)),
                            message: format!(
                                "text elements '{id_a}' and '{id_b}' overlap by {ow:.2}x{oh:.2}px"
                            ),
                        });
                    }
                }
            }
        }

        // 4c. LOW_CONTRAST for each <text> element against detected background shape or canvas bg.
        for &(leaf_pos, text_geom) in &texts {
            check_text_contrast(text_geom, &leaves[..leaf_pos], canvas_bg, &mut issues);
        }

        issues
    }
}

fn non_empty_id(id: &str) -> Option<String> {
    if id.is_empty() {
        None
    } else {
        Some(id.to_string())
    }
}

fn check_duplicate_ids(
    elem: &Element,
    counts: &mut HashMap<String, usize>,
    issues: &mut Vec<LintIssue>,
) {
    if let Some(id) = elem.id() {
        let count = counts.entry(id.to_string()).or_insert(0);
        *count += 1;
        if *count > 1 {
            issues.push(LintIssue {
                code: "DUPLICATE_ID".to_string(),
                severity: LintSeverity::Error,
                element_id: Some(id.to_string()),
                message: format!(
                    "duplicate element id '{id}' (occurrence #{count} on <{}>)",
                    elem.tag
                ),
            });
        }
    }
    for child in elem.child_elements() {
        check_duplicate_ids(child, counts, issues);
    }
}

fn check_broken_refs(elem: &Element, all_ids: &HashSet<&str>, issues: &mut Vec<LintIssue>) {
    for target in extract_element_refs(elem) {
        if !all_ids.contains(target.as_str()) {
            issues.push(LintIssue {
                code: "BROKEN_REF".to_string(),
                severity: LintSeverity::Error,
                element_id: elem.id().map(str::to_string),
                message: format!("element <{}> references missing id '#{target}'", elem.tag),
            });
        }
    }
    for child in elem.child_elements() {
        check_broken_refs(child, all_ids, issues);
    }
}

fn check_unreferenced_defs(
    elem: &Element,
    reachable: &HashSet<String>,
    issues: &mut Vec<LintIssue>,
) {
    if elem.tag == "defs" {
        for def_child in elem.child_elements() {
            if let Some(id) = def_child.id() {
                if !subtree_has_reachable_id(def_child, reachable) {
                    issues.push(LintIssue {
                        code: "UNREFERENCED_DEF".to_string(),
                        severity: LintSeverity::Info,
                        element_id: Some(id.to_string()),
                        message: format!(
                            "definition <{} id=\"{id}\"> inside <defs> is never referenced",
                            def_child.tag
                        ),
                    });
                }
            }
        }
        return;
    }
    for child in elem.child_elements() {
        check_unreferenced_defs(child, reachable, issues);
    }
}

fn subtree_has_reachable_id(elem: &Element, reachable: &HashSet<String>) -> bool {
    if let Some(id) = elem.id() {
        if reachable.contains(id) {
            return true;
        }
    }
    elem.child_elements()
        .any(|c| subtree_has_reachable_id(c, reachable))
}

fn check_degenerate(doc: &Document, geom: &ElementGeom, issues: &mut Vec<LintIssue>) {
    let is_degen = match geom.tag.as_str() {
        "rect" | "circle" | "ellipse" | "image" => {
            geom.geom_bbox.is_empty()
                || geom.geom_bbox.width() <= 1e-6
                || geom.geom_bbox.height() <= 1e-6
        }
        "line" | "polyline" | "polygon" | "path" => {
            geom.geom_bbox.is_empty()
                || (geom.geom_bbox.width() <= 1e-6 && geom.geom_bbox.height() <= 1e-6)
        }
        "text" => {
            let empty_text = non_empty_id(&geom.id)
                .and_then(|id| doc.find_by_id(&id))
                .map(|el| el.text_content().trim().is_empty())
                .unwrap_or(false);
            empty_text || geom.geom_bbox.is_empty()
        }
        _ => false,
    };

    if is_degen {
        let label = if geom.id.is_empty() {
            format!("<{}>", geom.tag)
        } else {
            format!("<{} id=\"{}\">", geom.tag, geom.id)
        };
        issues.push(LintIssue {
            code: "DEGENERATE_SHAPE".to_string(),
            severity: LintSeverity::Warning,
            element_id: non_empty_id(&geom.id),
            message: format!("degenerate or empty geometry on {label}"),
        });
    }
}

fn check_out_of_viewbox(geom: &ElementGeom, view_box: Rect, issues: &mut Vec<LintIssue>) {
    if geom.visual_bbox.is_empty() || view_box.is_empty() {
        return;
    }
    const EPS: f64 = 1e-3;
    let left_over = (view_box.min_x - geom.visual_bbox.min_x).max(0.0);
    let right_over = (geom.visual_bbox.max_x - view_box.max_x).max(0.0);
    let top_over = (view_box.min_y - geom.visual_bbox.min_y).max(0.0);
    let bottom_over = (geom.visual_bbox.max_y - view_box.max_y).max(0.0);

    if left_over > EPS || right_over > EPS || top_over > EPS || bottom_over > EPS {
        let mut deltas = Vec::new();
        if left_over > EPS {
            deltas.push(format!("left={left_over:.2}px"));
        }
        if right_over > EPS {
            deltas.push(format!("right={right_over:.2}px"));
        }
        if top_over > EPS {
            deltas.push(format!("top={top_over:.2}px"));
        }
        if bottom_over > EPS {
            deltas.push(format!("bottom={bottom_over:.2}px"));
        }
        let label = if geom.id.is_empty() {
            format!("<{}>", geom.tag)
        } else {
            format!("<{} id=\"{}\">", geom.tag, geom.id)
        };
        issues.push(LintIssue {
            code: "OUT_OF_VIEWBOX".to_string(),
            severity: LintSeverity::Warning,
            element_id: non_empty_id(&geom.id),
            message: format!("{label} extends outside viewBox ({})", deltas.join(", ")),
        });
    }
}

fn rect_strict_overlap(a: Rect, b: Rect) -> Option<(f64, f64)> {
    if a.is_empty() || b.is_empty() {
        return None;
    }
    let min_x = a.min_x.max(b.min_x);
    let max_x = a.max_x.min(b.max_x);
    let min_y = a.min_y.max(b.min_y);
    let max_y = a.max_y.min(b.max_y);
    if max_x > min_x && max_y > min_y {
        Some((max_x - min_x, max_y - min_y))
    } else {
        None
    }
}

fn detect_canvas_background(root: &Element) -> Color {
    // Check root inline background-color / background first.
    if let Some(bg) = root
        .get_style_prop("background-color")
        .or_else(|| root.get_style_prop("background"))
        .and_then(|v| Color::parse(&v))
    {
        return Color::blend_over(bg, Color::WHITE);
    }
    // Check Inkscape <sodipodi:namedview pagecolor="..."> if present.
    for child in root.child_elements() {
        if child.tag == "sodipodi:namedview" {
            if let Some(pc) = child.attr("pagecolor").and_then(Color::parse) {
                let op = child
                    .attr("inkscape:pageopacity")
                    .and_then(|s| s.parse::<f64>().ok())
                    .unwrap_or(1.0);
                return Color::blend_over(pc.with_opacity(op), Color::WHITE);
            }
        }
    }
    Color::WHITE
}

fn check_text_contrast(
    text_geom: &ElementGeom,
    preceding: &[&ElementGeom],
    canvas_bg: Color,
    issues: &mut Vec<LintIssue>,
) {
    let Some(fg_base) = text_geom
        .resolved_style
        .resolve_paint_color(&text_geom.resolved_style.fill)
    else {
        return;
    };

    let text_center = text_geom.geom_bbox.center();
    let mut bg = canvas_bg;

    for shape in preceding {
        if shape.tag == "text" || shape.tag == "line" || shape.geom_bbox.is_empty() {
            continue;
        }
        if shape.geom_bbox.contains_point(text_center) {
            if let Some(shape_fill) = shape
                .resolved_style
                .resolve_paint_color(&shape.resolved_style.fill)
            {
                let eff_alpha =
                    shape.resolved_style.fill_opacity * shape.resolved_style.effective_opacity;
                bg = Color::blend_over(shape_fill.with_opacity(eff_alpha), bg);
            }
        }
    }

    let fg_alpha =
        text_geom.resolved_style.fill_opacity * text_geom.resolved_style.effective_opacity;
    let effective_fg = Color::blend_over(fg_base.with_opacity(fg_alpha), bg);
    let ratio = Color::contrast_ratio(effective_fg, bg);
    let threshold = if text_geom.resolved_style.font_size >= 24.0 {
        3.0
    } else {
        4.5
    };

    if ratio < threshold {
        let label = if text_geom.id.is_empty() {
            "<text>".to_string()
        } else {
            format!("<text id=\"{}\">", text_geom.id)
        };
        issues.push(LintIssue {
            code: "LOW_CONTRAST".to_string(),
            severity: LintSeverity::Warning,
            element_id: non_empty_id(&text_geom.id),
            message: format!(
                "{label} contrast ratio {ratio:.2}:1 is below WCAG AA threshold {threshold:.1}:1 (fg={}, bg={})",
                effective_fg.to_hex(),
                bg.to_hex()
            ),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_all_seven_lint_issue_codes() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="200" viewBox="0 0 200 200">
            <defs>
                <linearGradient id="unusedGrad">
                    <stop offset="0%" stop-color="#000"/>
                </linearGradient>
            </defs>
            <!-- Background dark card -->
            <rect id="bg" x="0" y="0" width="200" height="200" fill="#222222"/>
            <!-- Out of viewBox -->
            <rect id="overflow_rect" x="180" y="10" width="50" height="30" fill="#ffffff"/>
            <!-- Degenerate zero-width rect -->
            <rect id="zero_rect" x="10" y="10" width="0" height="20" fill="#ffffff"/>
            <!-- Broken ref -->
            <use id="broken_use" href="#does_not_exist" x="10" y="10"/>
            <!-- Duplicate IDs -->
            <circle id="dup" cx="50" cy="50" r="10" fill="#ffffff"/>
            <circle id="dup" cx="80" cy="50" r="10" fill="#ffffff"/>
            <!-- Low contrast dark gray text on #222222 background -->
            <text id="t1" x="20" y="100" font-size="16" fill="#333333">Hello</text>
            <!-- Overlapping text with high contrast -->
            <text id="t2" x="25" y="102" font-size="16" fill="#ffffff">World</text>
        </svg>"##;

        let doc = Document::parse(svg).unwrap();
        let issues = doc.lint();
        let codes: Vec<&str> = issues.iter().map(|i| i.code.as_str()).collect();

        assert!(codes.contains(&"OUT_OF_VIEWBOX"), "issues={issues:?}");
        assert!(codes.contains(&"TEXT_OVERLAP"), "issues={issues:?}");
        assert!(codes.contains(&"LOW_CONTRAST"), "issues={issues:?}");
        assert!(codes.contains(&"DEGENERATE_SHAPE"), "issues={issues:?}");
        assert!(codes.contains(&"BROKEN_REF"), "issues={issues:?}");
        assert!(codes.contains(&"UNREFERENCED_DEF"), "issues={issues:?}");
        assert!(codes.contains(&"DUPLICATE_ID"), "issues={issues:?}");

        // Verify overflow delta message on overflow_rect
        let oob = issues
            .iter()
            .find(|i| {
                i.code == "OUT_OF_VIEWBOX" && i.element_id.as_deref() == Some("overflow_rect")
            })
            .expect("overflow_rect OOB");
        assert!(oob.message.contains("right=30.00px"), "msg={}", oob.message);

        // High-contrast t2 on #222222 should NOT be flagged for LOW_CONTRAST.
        assert!(!issues
            .iter()
            .any(|i| i.code == "LOW_CONTRAST" && i.element_id.as_deref() == Some("t2")));
    }

    #[test]
    fn clean_document_has_zero_issues() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="400" height="200" viewBox="0 0 400 200">
            <defs>
                <linearGradient id="g1">
                    <stop offset="0%" stop-color="#111111"/>
                    <stop offset="100%" stop-color="#333333"/>
                </linearGradient>
            </defs>
            <rect id="card" x="10" y="10" width="380" height="180" fill="url(#g1)"/>
            <rect id="panel" x="20" y="20" width="360" height="160" fill="#101820"/>
            <line id="sep" x1="20" y1="90" x2="380" y2="90" stroke="#ffffff" stroke-width="2"/>
            <text id="heading" x="40" y="65" font-size="24" fill="#ffffff">Inkless</text>
            <text id="sub" x="40" y="140" font-size="16" fill="#e0e0e0">Clean Vector SVG</text>
        </svg>"##;

        let doc = Document::parse(svg).unwrap();
        let issues = doc.lint();
        assert!(issues.is_empty(), "expected clean doc, got {issues:?}");
    }
}
