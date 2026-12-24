//! Shared SVG DOM inspection, geometry, path-conversion, transform, and mutation helpers.

use std::collections::HashSet;

use inkless_geom::{Path, Rect, Transform};
use inkless_svg::{element_to_path, CssRule, Document, Element, Node, ResolvedStyle};

/// Resolved ancestor transform and cascaded style context for an element in a [`Document`].
#[derive(Clone, Debug)]
pub struct ElementContext {
    pub parent_transform: Transform,
    pub world_transform: Transform,
    pub resolved_style: ResolvedStyle,
}

/// Formats a floating-point coordinate cleanly with up to `precision` decimals and no trailing zeros.
pub fn fmt_coord(val: f64, precision: usize) -> String {
    if !val.is_finite() {
        return "0".to_string();
    }
    let rounded = if val.abs() < 1e-9 { 0.0 } else { val };
    let mut s = format!("{rounded:.precision$}");
    if s.contains('.') {
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
    }
    if s == "-0" {
        "0".to_string()
    } else {
        s
    }
}

/// Resolves an element's parent world transform, full world transform, and cascaded [`ResolvedStyle`].
pub fn element_context(doc: &Document, id: &str) -> Option<ElementContext> {
    let clean = id.trim().strip_prefix('#').unwrap_or(id.trim());
    let css_rules = doc.css_rules();
    let root_style = ResolvedStyle::default().resolve_child(&doc.root.local_style(&css_rules));
    let root_t = doc.root.local_transform();
    if doc.root.id() == Some(clean) {
        return Some(ElementContext {
            parent_transform: Transform::identity(),
            world_transform: root_t,
            resolved_style: root_style,
        });
    }
    find_context_recursive(&doc.root, clean, &css_rules, &root_style, root_t)
}

fn find_context_recursive(
    parent: &Element,
    target_id: &str,
    css_rules: &[CssRule],
    parent_style: &ResolvedStyle,
    parent_transform: Transform,
) -> Option<ElementContext> {
    for child in parent.child_elements() {
        let local_style = child.local_style(css_rules);
        let resolved = parent_style.resolve_child(&local_style);
        let world_t = parent_transform.concat(child.local_transform());
        if child.id() == Some(target_id) {
            return Some(ElementContext {
                parent_transform,
                world_transform: world_t,
                resolved_style: resolved,
            });
        }
        if let Some(found) = find_context_recursive(child, target_id, css_rules, &resolved, world_t)
        {
            return Some(found);
        }
    }
    None
}

/// Computes the visual bounding box for a single element ID, falling back to `geom_bbox` if needed.
pub fn element_visual_bbox(doc: &Document, id: &str) -> Option<Rect> {
    let clean = id.trim().strip_prefix('#').unwrap_or(id.trim());
    if let Some(geom) = doc.query_id(clean) {
        if !geom.visual_bbox.is_empty() {
            return Some(geom.visual_bbox);
        }
        if !geom.geom_bbox.is_empty() {
            return Some(geom.geom_bbox);
        }
    }
    // Fallback for elements without query_all entry (e.g., hidden or empty transform)
    let ctx = element_context(doc, clean)?;
    let elem = doc.find_by_id(clean)?;
    let path = element_to_path(elem, &ctx.resolved_style)?;
    let bb = path.transform(ctx.world_transform).bbox();
    if bb.is_empty() {
        None
    } else {
        Some(bb)
    }
}

/// Computes the union visual bounding box across a list of element IDs.
pub fn selection_visual_bbox(doc: &Document, ids: &[String]) -> Rect {
    let mut acc = Rect::empty();
    for id in ids {
        if let Some(bb) = element_visual_bbox(doc, id) {
            acc = acc.union(bb);
        }
    }
    acc
}

/// Returns the local-space [`Path`] for an element ID along with its [`ElementContext`].
pub fn element_local_path(doc: &Document, id: &str) -> Result<(Path, ElementContext), String> {
    let clean = id.trim().strip_prefix('#').unwrap_or(id.trim());
    let ctx = element_context(doc, clean).ok_or_else(|| format!("element '#{clean}' not found"))?;
    let elem = doc
        .find_by_id(clean)
        .ok_or_else(|| format!("element '#{clean}' not found"))?;
    let path = element_to_path(elem, &ctx.resolved_style).ok_or_else(|| {
        format!(
            "element '#{clean}' (<{}>) cannot be converted to a path",
            elem.tag
        )
    })?;
    Ok((path, ctx))
}

/// Returns the world-space [`Path`] for an element ID along with its [`ElementContext`].
pub fn element_world_path(doc: &Document, id: &str) -> Result<(Path, ElementContext), String> {
    let (local, ctx) = element_local_path(doc, id)?;
    Ok((local.transform(ctx.world_transform), ctx))
}

/// Rewrites an [`Element`] in place as `<path d="...">`, preserving `id`, style, class, transform,
/// and non-geometry attributes.
pub fn rewrite_element_as_path(elem: &mut Element, path: &Path, preserve_transform: bool) {
    let was_text = elem.tag == "text";
    elem.tag = "path".to_string();
    elem.children.clear();

    const GEOM_ATTRS: &[&str] = &[
        "x",
        "y",
        "width",
        "height",
        "rx",
        "ry",
        "cx",
        "cy",
        "r",
        "x1",
        "y1",
        "x2",
        "y2",
        "points",
        "dx",
        "dy",
        "textLength",
        "lengthAdjust",
    ];
    const TEXT_ONLY_ATTRS: &[&str] = &[
        "font-size",
        "font-weight",
        "font-style",
        "font-family",
        "text-anchor",
        "letter-spacing",
    ];

    elem.attrs.retain(|(k, _)| {
        if GEOM_ATTRS.contains(&k.as_str()) {
            return false;
        }
        if was_text && TEXT_ONLY_ATTRS.contains(&k.as_str()) {
            return false;
        }
        if !preserve_transform && k == "transform" {
            return false;
        }
        true
    });

    elem.set_attr("d", path.to_svg_d(4));
}

/// Converts the element with `id` to a `<path>` in place, preserving its `id`, styling, and `transform`.
pub fn convert_element_to_path_in_place(doc: &mut Document, id: &str) -> Result<(), String> {
    let (path, _) = element_local_path(doc, id)?;
    let elem = doc
        .find_by_id_mut(id)
        .ok_or_else(|| format!("element '#{id}' not found"))?;
    rewrite_element_as_path(elem, &path, true);
    Ok(())
}

/// Replaces element `id` with `<path>` geometry specified in world coordinates, transforming back
/// into the element's parent coordinate space and clearing its local `transform`.
pub fn set_element_world_path(
    doc: &mut Document,
    id: &str,
    world_path: &Path,
    parent_transform: Transform,
) -> Result<(), String> {
    let local_path = if let Some(inv) = parent_transform.invert() {
        world_path.transform(inv)
    } else {
        world_path.clone()
    };
    let elem = doc
        .find_by_id_mut(id)
        .ok_or_else(|| format!("element '#{id}' not found"))?;
    rewrite_element_as_path(elem, &local_path, false);
    Ok(())
}

/// Applies a world-space affine transform `world_op` onto element `id` by updating its local
/// `transform` attribute so its resulting world transform becomes `world_op * old_world`.
pub fn apply_world_transform(
    doc: &mut Document,
    id: &str,
    world_op: Transform,
) -> Result<(), String> {
    let ctx = element_context(doc, id).ok_or_else(|| format!("element '#{id}' not found"))?;
    let elem = doc
        .find_by_id_mut(id)
        .ok_or_else(|| format!("element '#{id}' not found"))?;
    let old_local = elem.local_transform();
    let delta_in_parent = if ctx.parent_transform.is_identity() {
        world_op
    } else if let Some(inv) = ctx.parent_transform.invert() {
        inv.concat(world_op).concat(ctx.parent_transform)
    } else {
        world_op
    };
    let new_local = delta_in_parent.concat(old_local);
    if new_local.is_identity() {
        elem.remove_attr("transform");
    } else {
        elem.set_attr("transform", new_local.to_svg_string());
    }
    Ok(())
}

/// Collects all element IDs currently present anywhere in the document.
pub fn collect_all_doc_ids(root: &Element, out: &mut HashSet<String>) {
    if let Some(id) = root.id() {
        out.insert(id.to_string());
    }
    for child in root.child_elements() {
        collect_all_doc_ids(child, out);
    }
}

fn next_unique_from_set(used: &mut HashSet<String>, base: &str) -> String {
    let prefix = if base.is_empty() { "elem" } else { base };
    let mut n = 1usize;
    loop {
        let candidate = format!("{prefix}_{n}");
        if used.insert(candidate.clone()) {
            return candidate;
        }
        n += 1;
    }
}

fn reassign_subtree_ids(
    elem: &mut Element,
    used: &mut HashSet<String>,
    explicit_root_id: Option<&str>,
) {
    let new_id = if let Some(forced) = explicit_root_id {
        used.insert(forced.to_string());
        forced.to_string()
    } else {
        let base = elem.id().unwrap_or(&elem.tag).to_string();
        next_unique_from_set(used, &base)
    };
    elem.set_id(new_id);

    for child in elem.child_elements_mut() {
        if child.id().is_some() {
            reassign_subtree_ids(child, used, None);
        } else {
            reassign_descendant_ids_only(child, used);
        }
    }
}

fn reassign_descendant_ids_only(elem: &mut Element, used: &mut HashSet<String>) {
    for child in elem.child_elements_mut() {
        if child.id().is_some() {
            reassign_subtree_ids(child, used, None);
        } else {
            reassign_descendant_ids_only(child, used);
        }
    }
}

/// Duplicates element `id` directly after the original inside its parent, assigning fresh unique
/// IDs to the clone and any descendants. Returns the new clone's ID.
pub fn duplicate_element_by_id(
    doc: &mut Document,
    id: &str,
    explicit_new_id: Option<&str>,
) -> Result<String, String> {
    let clean = id.trim().strip_prefix('#').unwrap_or(id.trim());
    let mut used = HashSet::new();
    collect_all_doc_ids(&doc.root, &mut used);

    if let Some(forced) = explicit_new_id {
        if used.contains(forced) {
            return Err(format!("element id '{forced}' already exists"));
        }
    }

    let mut cloned = doc
        .find_by_id(clean)
        .ok_or_else(|| format!("element '#{clean}' not found"))?
        .clone();

    reassign_subtree_ids(&mut cloned, &mut used, explicit_new_id);
    let new_id = cloned.id().unwrap_or("").to_string();

    if !insert_after_id(&mut doc.root, clean, cloned) {
        return Err(format!("cannot duplicate root element '#{clean}'"));
    }
    Ok(new_id)
}

fn insert_after_id(parent: &mut Element, target_id: &str, sibling: Element) -> bool {
    if let Some(idx) = parent.children.iter().position(|node| match node {
        Node::Element(el) => el.id() == Some(target_id),
        Node::Text(_) => false,
    }) {
        parent.children.insert(idx + 1, Node::Element(sibling));
        return true;
    }
    for child in parent.child_elements_mut() {
        if insert_after_id(child, target_id, sibling.clone()) {
            return true;
        }
    }
    false
}

/// Replaces element `target_id` inside its parent with a slice of replacement elements.
pub fn replace_element_with_many(
    root: &mut Element,
    target_id: &str,
    replacements: Vec<Element>,
) -> bool {
    if let Some(idx) = root.children.iter().position(|node| match node {
        Node::Element(el) => el.id() == Some(target_id),
        Node::Text(_) => false,
    }) {
        let nodes = replacements.into_iter().map(Node::Element);
        root.children.splice(idx..=idx, nodes);
        return true;
    }
    for child in root.child_elements_mut() {
        if replace_element_with_many(child, target_id, replacements.clone()) {
            return true;
        }
    }
    false
}

/// Breaks a multi-subpath element into separate `<path>` sibling elements.
/// Returns the IDs of all resulting `<path>` elements.
pub fn break_apart_element_by_id(doc: &mut Document, id: &str) -> Result<Vec<String>, String> {
    let clean = id.trim().strip_prefix('#').unwrap_or(id.trim());
    let (path, _) = element_local_path(doc, clean)?;
    let parts = path.split_subpaths();
    if parts.len() <= 1 {
        convert_element_to_path_in_place(doc, clean)?;
        return Ok(vec![clean.to_string()]);
    }

    let template = doc
        .find_by_id(clean)
        .ok_or_else(|| format!("element '#{clean}' not found"))?
        .clone();

    let mut used = HashSet::new();
    collect_all_doc_ids(&doc.root, &mut used);

    let mut replacements = Vec::with_capacity(parts.len());
    let mut new_ids = Vec::with_capacity(parts.len());

    for (idx, sub_path) in parts.iter().enumerate() {
        let mut piece = template.clone();
        rewrite_element_as_path(&mut piece, sub_path, true);
        let piece_id = if idx == 0 {
            clean.to_string()
        } else {
            next_unique_from_set(&mut used, clean)
        };
        piece.set_id(piece_id.clone());
        new_ids.push(piece_id);
        replacements.push(piece);
    }

    if !replace_element_with_many(&mut doc.root, clean, replacements) {
        return Err(format!("could not break apart element '#{clean}'"));
    }

    Ok(new_ids)
}

/// Converts every `<text>` element in `doc` (outside `<defs>`) into an outlined `<path>` element
/// in place, preserving `id`, style, and `transform` (used for `--export-text-to-path`).
pub fn convert_all_text_to_paths(doc: &mut Document) {
    let css_rules = doc.css_rules();
    let root_style = ResolvedStyle::default().resolve_child(&doc.root.local_style(&css_rules));
    convert_text_recursive(&mut doc.root, &css_rules, &root_style);
}

fn convert_text_recursive(elem: &mut Element, css_rules: &[CssRule], parent_style: &ResolvedStyle) {
    for child in elem.child_elements_mut() {
        if matches!(child.tag.as_str(), "defs" | "style" | "metadata") {
            continue;
        }
        let local_style = child.local_style(css_rules);
        let resolved = parent_style.resolve_child(&local_style);
        if child.tag == "text" {
            if let Some(path) = element_to_path(child, &resolved) {
                rewrite_element_as_path(child, &path, true);
            }
        } else {
            convert_text_recursive(child, css_rules, &resolved);
        }
    }
}

/// Formats all visible elements with IDs as Inkscape `--query-all` CSV lines (`id,x,y,w,h`).
pub fn format_query_all(doc: &Document) -> String {
    let mut lines = Vec::new();
    for geom in doc.query_all() {
        if geom.id.is_empty() || geom.visual_bbox.is_empty() {
            continue;
        }
        let bb = geom.visual_bbox;
        lines.push(format!(
            "{},{},{},{},{}",
            geom.id,
            fmt_coord(bb.min_x, 4),
            fmt_coord(bb.min_y, 4),
            fmt_coord(bb.width(), 4),
            fmt_coord(bb.height(), 4),
        ));
    }
    lines.join("\n")
}
