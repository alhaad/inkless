//! Inkscape `--actions` parser and execution engine.

use std::collections::HashSet;

use inkless_geom::{
    boolean_op, chamfer_corners, fillet_corners, mirror_symmetry, offset_path, simplify_path,
    stroke_to_path as geom_stroke_to_path, BoolOp, Path, Point, Rect, Transform,
};
use inkless_svg::{Color, Element, Paint};

use crate::dom_ops::{
    apply_world_transform, break_apart_element_by_id, convert_element_to_path_in_place,
    duplicate_element_by_id, element_local_path, element_visual_bbox, element_world_path,
    fmt_coord, format_query_all, rewrite_element_as_path, selection_visual_bbox,
    set_element_world_path,
};
use crate::session::{ExportFormat, ExportRequest, Session};

/// Default flatten/boolean tolerance in user units (CSS px).
const GEOM_TOL: f64 = 0.25;

/// Output collected from executing a semicolon-separated Inkscape `--actions` pipeline.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ActionOutput {
    pub logs: Vec<String>,
    pub exports: Vec<ExportRequest>,
    /// Query lines (e.g. `id,x,y,w,h` from `query-all`, or scalar values from `query-x`/`query-y`/`query-width`/`query-height`).
    pub queries: Vec<String>,
}

/// Parses and executes a semicolon-separated Inkscape `--actions` string against `session`.
pub fn run_actions(session: &mut Session, actions_str: &str) -> Result<ActionOutput, String> {
    let parsed = parse_action_list(actions_str)?;
    let mut output = ActionOutput::default();

    for (name, arg) in parsed {
        execute_single_action(session, &name, arg.as_deref(), &mut output)?;
    }

    Ok(output)
}

/// Parses semicolon-separated Inkscape actions (`name` or `name:arg`), respecting quoted strings.
fn parse_action_list(input: &str) -> Result<Vec<(String, Option<String>)>, String> {
    let mut actions = Vec::new();
    let mut cur = String::new();
    let mut in_quote: Option<char> = None;
    let mut chars = input.chars().peekable();

    while let Some(ch) = chars.next() {
        match in_quote {
            Some(q) => {
                if ch == '\\' {
                    if let Some(&next) = chars.peek() {
                        if next == q || next == '\\' {
                            cur.push(ch);
                            cur.push(chars.next().unwrap());
                            continue;
                        }
                    }
                }
                if ch == q {
                    in_quote = None;
                }
                cur.push(ch);
            }
            None => match ch {
                '"' | '\'' => {
                    in_quote = Some(ch);
                    cur.push(ch);
                }
                ';' | '\n' => {
                    push_parsed_action(&cur, &mut actions)?;
                    cur.clear();
                }
                _ => cur.push(ch),
            },
        }
    }

    if let Some(q) = in_quote {
        return Err(format!("unterminated {q} quote in actions string"));
    }
    push_parsed_action(&cur, &mut actions)?;
    Ok(actions)
}

fn push_parsed_action(raw: &str, out: &mut Vec<(String, Option<String>)>) -> Result<(), String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(());
    }
    // Split on first ':' outside quotes.
    let mut colon_idx = None;
    let mut quote: Option<char> = None;
    for (idx, ch) in trimmed.char_indices() {
        match quote {
            Some(q) if ch == q => quote = None,
            Some(_) => {}
            None if ch == '"' || ch == '\'' => quote = Some(ch),
            None if ch == ':' => {
                colon_idx = Some(idx);
                break;
            }
            None => {}
        }
    }

    let (name, arg) = match colon_idx {
        Some(idx) => {
            let n = trimmed[..idx].trim().to_ascii_lowercase();
            let a = trimmed[idx + 1..].trim().to_string();
            (n, Some(a))
        }
        None => (trimmed.to_ascii_lowercase(), None),
    };

    if name.is_empty() {
        return Err(format!("empty action name in '{trimmed}'"));
    }
    out.push((name, arg));
    Ok(())
}

fn unquote(s: &str) -> String {
    let t = s.trim();
    if t.len() >= 2
        && ((t.starts_with('"') && t.ends_with('"')) || (t.starts_with('\'') && t.ends_with('\'')))
    {
        let inner = &t[1..t.len() - 1];
        let mut out = String::with_capacity(inner.len());
        let mut chars = inner.chars();
        while let Some(c) = chars.next() {
            if c == '\\' {
                if let Some(next) = chars.next() {
                    out.push(next);
                }
            } else {
                out.push(c);
            }
        }
        out
    } else {
        t.to_string()
    }
}

/// Splits comma-separated arguments respecting quotes.
fn split_csv_args(arg: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut chars = arg.chars().peekable();

    while let Some(ch) = chars.next() {
        match quote {
            Some(q) => {
                if ch == '\\' {
                    if let Some(&next) = chars.peek() {
                        if next == q || next == '\\' {
                            cur.push(ch);
                            cur.push(chars.next().unwrap());
                            continue;
                        }
                    }
                }
                if ch == q {
                    quote = None;
                }
                cur.push(ch);
            }
            None => match ch {
                '"' | '\'' => {
                    quote = Some(ch);
                    cur.push(ch);
                }
                ',' => {
                    parts.push(unquote(&cur));
                    cur.clear();
                }
                _ => cur.push(ch),
            },
        }
    }
    if !cur.trim().is_empty() || !parts.is_empty() {
        parts.push(unquote(&cur));
    }
    parts
}

/// Splits an argument at the first comma outside quotes into `(key, value)`.
fn split_first_comma(arg: &str) -> Option<(String, String)> {
    let mut quote: Option<char> = None;
    for (idx, ch) in arg.char_indices() {
        match quote {
            Some(q) if ch == q => quote = None,
            Some(_) => {}
            None if ch == '"' || ch == '\'' => quote = Some(ch),
            None if ch == ',' => {
                let left = unquote(&arg[..idx]);
                let right = unquote(&arg[idx + 1..]);
                return Some((left, right));
            }
            None => {}
        }
    }
    None
}

fn require_arg<'a>(action: &str, arg: Option<&'a str>) -> Result<&'a str, String> {
    arg.map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("action '{action}' requires an argument"))
}

fn parse_f64_arg(action: &str, raw: &str) -> Result<f64, String> {
    let cleaned = unquote(raw);
    cleaned
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .ok_or_else(|| format!("action '{action}': invalid number '{cleaned}'"))
}

fn add_unique_selection(session: &mut Session, ids: impl IntoIterator<Item = String>) {
    let mut sel = session.selection().to_vec();
    for id in ids {
        if !sel.contains(&id) {
            sel.push(id);
        }
    }
    session.set_selection(sel);
}

fn collect_all_non_def_ids(root: &Element, out: &mut Vec<String>) {
    for child in root.child_elements() {
        if matches!(
            child.tag.as_str(),
            "defs" | "style" | "metadata" | "title" | "desc" | "sodipodi:namedview"
        ) || child.tag.starts_with("sodipodi:")
            || child.tag.starts_with("inkscape:")
        {
            continue;
        }
        if let Some(id) = child.id() {
            if !id.is_empty() {
                out.push(id.to_string());
            }
        }
        collect_all_non_def_ids(child, out);
    }
}

fn execute_single_action(
    session: &mut Session,
    name: &str,
    arg: Option<&str>,
    output: &mut ActionOutput,
) -> Result<(), String> {
    match name {
        // ---- Selection ----
        "select-by-id" => {
            let raw = require_arg(name, arg)?;
            let mut found = Vec::new();
            for item in split_csv_args(raw) {
                let clean = item.trim().strip_prefix('#').unwrap_or(item.trim());
                if clean.is_empty() {
                    continue;
                }
                if session.document().find_by_id(clean).is_some() {
                    found.push(clean.to_string());
                } else {
                    output
                        .logs
                        .push(format!("warning: element '{clean}' not found"));
                }
            }
            add_unique_selection(session, found);
        }
        "select-by-class" => {
            let cls = unquote(require_arg(name, arg)?);
            let cls = cls.trim().strip_prefix('.').unwrap_or(cls.trim());
            let ids = session.document().ids_by_class(cls);
            add_unique_selection(session, ids);
        }
        "select-by-element" => {
            let tag = unquote(require_arg(name, arg)?);
            let ids = session.document().ids_by_tag(tag.trim());
            add_unique_selection(session, ids);
        }
        "select-all" => {
            let mode = arg.map(unquote).unwrap_or_default().to_ascii_lowercase();
            let ids = match mode.as_str() {
                "" => session.document().all_drawable_ids(),
                "all" => {
                    let mut all = Vec::new();
                    collect_all_non_def_ids(&session.document().root, &mut all);
                    all
                }
                "layers" => session
                    .document()
                    .layers()
                    .into_iter()
                    .map(|(id, _)| id)
                    .filter(|id| !id.is_empty())
                    .collect(),
                other => {
                    return Err(format!("unknown select-all mode '{other}'"));
                }
            };
            session.set_selection(ids);
        }
        "select-clear" => {
            session.set_selection(Vec::new());
        }
        "select-invert" => {
            let current: HashSet<String> = session.selection().iter().cloned().collect();
            let inverted: Vec<String> = session
                .document()
                .all_drawable_ids()
                .into_iter()
                .filter(|id| !current.contains(id))
                .collect();
            session.set_selection(inverted);
        }
        "select-list" => {
            for id in session.selection() {
                output.logs.push(id.clone());
            }
        }

        // ---- Path Conversion & Booleans ----
        "object-to-path" => {
            let ids = session.selection().to_vec();
            if ids.is_empty() {
                return Ok(());
            }
            session.snapshot_for_undo();
            for id in &ids {
                convert_element_to_path_in_place(session.document_mut(), id)?;
            }
        }
        "path-union" => run_boolean_action(session, BoolOp::Union, name)?,
        "path-difference" => run_boolean_action(session, BoolOp::Difference, name)?,
        "path-intersection" => run_boolean_action(session, BoolOp::Intersection, name)?,
        "path-exclusion" => run_boolean_action(session, BoolOp::Exclusion, name)?,
        "path-combine" => {
            let ids = session.selection().to_vec();
            if ids.is_empty() {
                return Err("path-combine requires at least 1 selected element".to_string());
            }
            let (mut combined, first_ctx) = element_world_path(session.document(), &ids[0])?;
            for id in &ids[1..] {
                let (p, _) = element_world_path(session.document(), id)?;
                combined.append(&p);
            }
            session.snapshot_for_undo();
            set_element_world_path(
                session.document_mut(),
                &ids[0],
                &combined,
                first_ctx.parent_transform,
            )?;
            for id in &ids[1..] {
                session.document_mut().remove_by_id(id);
            }
            session.set_selection(vec![ids[0].clone()]);
        }
        "path-break-apart" => {
            let ids = session.selection().to_vec();
            if ids.is_empty() {
                return Ok(());
            }
            session.snapshot_for_undo();
            let mut new_sel = Vec::new();
            for id in &ids {
                let parts = break_apart_element_by_id(session.document_mut(), id)?;
                new_sel.extend(parts);
            }
            session.set_selection(new_sel);
        }
        "path-simplify" => {
            let tol = match arg {
                Some(a) if !a.trim().is_empty() => parse_f64_arg(name, a)?,
                _ => 1.0,
            };
            apply_unary_path_op(session, |path, _| simplify_path(path, tol))?;
        }
        "path-reverse" => {
            apply_unary_path_op(session, |path, _| path.reverse())?;
        }
        "path-inset" => {
            let dist = match arg {
                Some(a) if !a.trim().is_empty() => parse_f64_arg(name, a)?.abs(),
                _ => 2.0,
            };
            apply_unary_path_op(session, |path, ctx| {
                offset_path(
                    path,
                    -dist,
                    ctx.resolved_style.stroke_linejoin,
                    ctx.resolved_style.stroke_miterlimit,
                    GEOM_TOL,
                )
            })?;
        }
        "path-outset" => {
            let dist = match arg {
                Some(a) if !a.trim().is_empty() => parse_f64_arg(name, a)?.abs(),
                _ => 2.0,
            };
            apply_unary_path_op(session, |path, ctx| {
                offset_path(
                    path,
                    dist,
                    ctx.resolved_style.stroke_linejoin,
                    ctx.resolved_style.stroke_miterlimit,
                    GEOM_TOL,
                )
            })?;
        }
        "stroke-to-path" => {
            let ids = session.selection().to_vec();
            if ids.is_empty() {
                return Ok(());
            }
            let mut planned = Vec::with_capacity(ids.len());
            for id in &ids {
                let (path, ctx) = element_local_path(session.document(), id)?;
                let st = &ctx.resolved_style;
                let dash = if st.stroke_dasharray.is_empty() {
                    None
                } else {
                    Some(st.stroke_dasharray.as_slice())
                };
                let expanded = geom_stroke_to_path(
                    &path,
                    st.stroke_width,
                    st.stroke_linecap,
                    st.stroke_linejoin,
                    st.stroke_miterlimit,
                    dash,
                    GEOM_TOL,
                );
                let new_fill = match &st.stroke {
                    Paint::None => None,
                    other => Some(other.to_svg_string()),
                };
                planned.push((id.clone(), expanded, new_fill));
            }
            session.snapshot_for_undo();
            for (id, expanded, new_fill) in planned {
                if let Some(elem) = session.document_mut().find_by_id_mut(&id) {
                    rewrite_element_as_path(elem, &expanded, true);
                    if let Some(fill_val) = new_fill {
                        elem.set_style_prop("fill", &fill_val);
                    }
                    elem.set_style_prop("stroke", "none");
                    elem.remove_attr("stroke-width");
                    elem.remove_attr("stroke-dasharray");
                    elem.remove_attr("stroke-dashoffset");
                    elem.remove_attr("stroke-linecap");
                    elem.remove_attr("stroke-linejoin");
                }
            }
        }

        // ---- LPEs ----
        "lpe-fillet" => {
            let radius = parse_f64_arg(name, require_arg(name, arg)?)?;
            apply_unary_path_op(session, |path, _| fillet_corners(path, radius))?;
        }
        "lpe-chamfer" => {
            let dist = parse_f64_arg(name, require_arg(name, arg)?)?;
            apply_unary_path_op(session, |path, _| chamfer_corners(path, dist))?;
        }
        "lpe-mirror" => {
            let raw = require_arg(name, arg)?;
            let parts = split_csv_args(raw);
            let axis = parts
                .first()
                .map(|s| s.trim().to_ascii_lowercase())
                .unwrap_or_default();
            let axis_pos: Option<f64> = parts.get(1).and_then(|s| s.trim().parse::<f64>().ok());
            if !matches!(axis.as_str(), "x" | "y" | "vertical" | "horizontal") {
                return Err(format!("lpe-mirror expects 'x' or 'y', got '{axis}'"));
            }
            apply_unary_path_op(session, |path, _| {
                let bb = path.bbox();
                let (p1, p2) = match axis.as_str() {
                    "x" | "vertical" => {
                        let x = axis_pos.unwrap_or(bb.max_x);
                        (Point::new(x, bb.min_y), Point::new(x, bb.max_y + 1.0))
                    }
                    _ => {
                        let y = axis_pos.unwrap_or(bb.max_y);
                        (Point::new(bb.min_x, y), Point::new(bb.max_x + 1.0, y))
                    }
                };
                mirror_symmetry(path, p1, p2, true)
            })?;
        }

        // ---- Transforms & Alignment ----
        "transform-translate" => {
            let raw = require_arg(name, arg)?;
            let parts = split_csv_args(raw);
            if parts.len() != 2 {
                return Err(format!("transform-translate expects 'dx,dy', got '{raw}'"));
            }
            let dx = parse_f64_arg(name, &parts[0])?;
            let dy = parse_f64_arg(name, &parts[1])?;
            let ids = session.selection().to_vec();
            if !ids.is_empty() {
                session.snapshot_for_undo();
                let op = Transform::translate(dx, dy);
                for id in &ids {
                    apply_world_transform(session.document_mut(), id, op)?;
                }
            }
        }
        "transform-scale" => {
            let raw = require_arg(name, arg)?;
            let parts = split_csv_args(raw);
            if parts.is_empty() || parts.len() > 2 {
                return Err(format!("transform-scale expects 'sx[,sy]', got '{raw}'"));
            }
            let sx = parse_f64_arg(name, &parts[0])?;
            let sy = if parts.len() == 2 {
                parse_f64_arg(name, &parts[1])?
            } else {
                sx
            };
            let ids = session.selection().to_vec();
            if !ids.is_empty() {
                let sel_bb = selection_visual_bbox(session.document(), &ids);
                let c = if sel_bb.is_empty() {
                    Point::ZERO
                } else {
                    sel_bb.center()
                };
                let op = Transform::translate(c.x, c.y)
                    .concat(Transform::scale(sx, sy))
                    .concat(Transform::translate(-c.x, -c.y));
                session.snapshot_for_undo();
                for id in &ids {
                    apply_world_transform(session.document_mut(), id, op)?;
                }
            }
        }
        "transform-rotate" => {
            let deg = parse_f64_arg(name, require_arg(name, arg)?)?;
            let ids = session.selection().to_vec();
            if !ids.is_empty() {
                let sel_bb = selection_visual_bbox(session.document(), &ids);
                let c = if sel_bb.is_empty() {
                    Point::ZERO
                } else {
                    sel_bb.center()
                };
                let op = Transform::rotate_around_deg(deg, c.x, c.y);
                session.snapshot_for_undo();
                for id in &ids {
                    apply_world_transform(session.document_mut(), id, op)?;
                }
            }
        }
        "object-flip-horizontal" => {
            let ids = session.selection().to_vec();
            if !ids.is_empty() {
                let sel_bb = selection_visual_bbox(session.document(), &ids);
                let cx = if sel_bb.is_empty() {
                    0.0
                } else {
                    sel_bb.center().x
                };
                let op = Transform::translate(cx, 0.0)
                    .concat(Transform::scale(-1.0, 1.0))
                    .concat(Transform::translate(-cx, 0.0));
                session.snapshot_for_undo();
                for id in &ids {
                    apply_world_transform(session.document_mut(), id, op)?;
                }
            }
        }
        "object-flip-vertical" => {
            let ids = session.selection().to_vec();
            if !ids.is_empty() {
                let sel_bb = selection_visual_bbox(session.document(), &ids);
                let cy = if sel_bb.is_empty() {
                    0.0
                } else {
                    sel_bb.center().y
                };
                let op = Transform::translate(0.0, cy)
                    .concat(Transform::scale(1.0, -1.0))
                    .concat(Transform::translate(0.0, -cy));
                session.snapshot_for_undo();
                for id in &ids {
                    apply_world_transform(session.document_mut(), id, op)?;
                }
            }
        }
        "object-align" => {
            run_align_action(session, require_arg(name, arg)?)?;
        }
        "object-distribute" => {
            run_distribute_action(session, require_arg(name, arg)?)?;
        }

        // ---- DOM & Attributes ----
        "object-set-attribute" => {
            let raw = require_arg(name, arg)?;
            let (attr_name, attr_val) = split_first_comma(raw)
                .ok_or_else(|| format!("object-set-attribute expects 'name,val', got '{raw}'"))?;
            let ids = session.selection().to_vec();
            if !ids.is_empty() {
                session.snapshot_for_undo();
                for id in &ids {
                    if let Some(el) = session.document_mut().find_by_id_mut(id) {
                        el.set_attr(attr_name.trim(), attr_val.as_str());
                    }
                }
            }
        }
        "object-set-property" => {
            let raw = require_arg(name, arg)?;
            let (prop_name, prop_val) = split_first_comma(raw)
                .ok_or_else(|| format!("object-set-property expects 'name,val', got '{raw}'"))?;
            let ids = session.selection().to_vec();
            if !ids.is_empty() {
                session.snapshot_for_undo();
                for id in &ids {
                    if let Some(el) = session.document_mut().find_by_id_mut(id) {
                        el.set_style_prop(prop_name.trim(), prop_val.as_str());
                    }
                }
            }
        }
        "object-remove-attribute" => {
            let attr_name = unquote(require_arg(name, arg)?);
            let ids = session.selection().to_vec();
            if !ids.is_empty() {
                session.snapshot_for_undo();
                for id in &ids {
                    if let Some(el) = session.document_mut().find_by_id_mut(id) {
                        el.remove_attr(attr_name.trim());
                    }
                }
            }
        }
        "delete" | "edit-delete" => {
            let ids = session.selection().to_vec();
            if !ids.is_empty() {
                session.snapshot_for_undo();
                for id in &ids {
                    session.document_mut().remove_by_id(id);
                }
                session.set_selection(Vec::new());
            }
        }
        "duplicate" | "edit-duplicate" => {
            let ids = session.selection().to_vec();
            if !ids.is_empty() {
                session.snapshot_for_undo();
                let mut dup_ids = Vec::with_capacity(ids.len());
                for id in &ids {
                    let new_id = duplicate_element_by_id(session.document_mut(), id, None)?;
                    dup_ids.push(new_id);
                }
                session.set_selection(dup_ids);
            }
        }
        "fit-canvas-to-drawing" => {
            let bb = session.document().drawing_bbox();
            if !bb.is_empty() {
                session.snapshot_for_undo();
                session
                    .document_mut()
                    .set_canvas(bb.width(), bb.height(), bb);
            }
        }
        "fit-canvas-to-selection" => {
            let bb = selection_visual_bbox(session.document(), session.selection());
            if !bb.is_empty() {
                session.snapshot_for_undo();
                session
                    .document_mut()
                    .set_canvas(bb.width(), bb.height(), bb);
            }
        }

        // ---- Queries ----
        "query-all" => {
            let csv = format_query_all(session.document());
            for line in csv.lines() {
                if !line.is_empty() {
                    output.queries.push(line.to_string());
                }
            }
        }
        "query-x" | "query-y" | "query-width" | "query-height" => {
            let bb = if session.selection().is_empty() {
                session.document().drawing_bbox()
            } else {
                selection_visual_bbox(session.document(), session.selection())
            };
            let val = if bb.is_empty() {
                0.0
            } else {
                match name {
                    "query-x" => bb.min_x,
                    "query-y" => bb.min_y,
                    "query-width" => bb.width(),
                    "query-height" => bb.height(),
                    _ => 0.0,
                }
            };
            output.queries.push(fmt_coord(val, 4));
        }

        // ---- Export Actions ----
        "export-filename" => {
            let path = unquote(require_arg(name, arg)?);
            session.export_config.filename = Some(path);
        }
        "export-type" => {
            let kind = unquote(require_arg(name, arg)?).to_ascii_lowercase();
            match kind.trim() {
                "svg" => {
                    session.export_config.export_type = ExportFormat::Svg;
                    session.export_config.plain_svg = false;
                    session.export_config.optimized_svg = false;
                    session.export_config.explicit_format = true;
                }
                "plain-svg" | "plainsvg" => {
                    session.export_config.export_type = ExportFormat::PlainSvg;
                    session.export_config.plain_svg = true;
                    session.export_config.optimized_svg = false;
                    session.export_config.explicit_format = true;
                }
                "optimized-svg" | "optimizedsvg" => {
                    session.export_config.export_type = ExportFormat::OptimizedSvg;
                    session.export_config.plain_svg = false;
                    session.export_config.optimized_svg = true;
                    session.export_config.explicit_format = true;
                }
                "png" => {
                    session.export_config.export_type = ExportFormat::Png;
                    session.export_config.plain_svg = false;
                    session.export_config.optimized_svg = false;
                    session.export_config.explicit_format = true;
                }
                "pdf" => {
                    session.export_config.export_type = ExportFormat::Pdf;
                    session.export_config.plain_svg = false;
                    session.export_config.optimized_svg = false;
                    session.export_config.explicit_format = true;
                }
                other => {
                    return Err(format!(
                        "unsupported export-type '{other}' (expected svg, png, or pdf)"
                    ));
                }
            }
        }
        "export-plain-svg" => {
            session.export_config.plain_svg = true;
            session.export_config.optimized_svg = false;
            session.export_config.export_type = ExportFormat::PlainSvg;
            session.export_config.explicit_format = true;
        }
        "export-optimized-svg" => {
            session.export_config.optimized_svg = true;
            session.export_config.plain_svg = false;
            session.export_config.export_type = ExportFormat::OptimizedSvg;
            session.export_config.explicit_format = true;
        }
        "export-area-drawing" => {
            session.export_config.area_drawing = true;
            session.export_config.area_page = false;
            session.export_config.custom_area = None;
        }
        "export-area-page" => {
            session.export_config.area_page = true;
            session.export_config.area_drawing = false;
            session.export_config.custom_area = None;
        }
        "export-area" => {
            let raw = unquote(require_arg(name, arg)?);
            let coords: Vec<&str> = raw
                .split([':', ','])
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .collect();
            if coords.len() != 4 {
                return Err(format!("export-area expects 'x0:y0:x1:y1', got '{raw}'"));
            }
            let x0 = parse_f64_arg(name, coords[0])?;
            let y0 = parse_f64_arg(name, coords[1])?;
            let x1 = parse_f64_arg(name, coords[2])?;
            let y1 = parse_f64_arg(name, coords[3])?;
            let rect = Rect::new(x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1));
            session.export_config.custom_area = Some(rect);
            session.export_config.area_drawing = false;
            session.export_config.area_page = false;
        }
        "export-id" => {
            let id = unquote(require_arg(name, arg)?);
            let clean = id.trim().strip_prefix('#').unwrap_or(id.trim()).to_string();
            session.export_config.export_id = Some(clean);
        }
        "export-id-only" => {
            session.export_config.export_id_only = true;
        }
        "export-dpi" => {
            let dpi = parse_f64_arg(name, require_arg(name, arg)?)?;
            if dpi <= 0.0 {
                return Err("export-dpi must be positive".to_string());
            }
            session.export_config.dpi = dpi;
        }
        "export-width" => {
            let raw = unquote(require_arg(name, arg)?);
            let w = raw
                .trim()
                .parse::<u32>()
                .map_err(|_| format!("export-width: invalid integer '{raw}'"))?;
            session.export_config.width = Some(w);
        }
        "export-height" => {
            let raw = unquote(require_arg(name, arg)?);
            let h = raw
                .trim()
                .parse::<u32>()
                .map_err(|_| format!("export-height: invalid integer '{raw}'"))?;
            session.export_config.height = Some(h);
        }
        "export-background" => {
            let raw = unquote(require_arg(name, arg)?);
            let color = Color::parse(raw.trim())
                .ok_or_else(|| format!("export-background: invalid color '{raw}'"))?;
            session.export_config.background = Some(color);
        }
        "export-text-to-path" => {
            session.export_config.text_to_path = true;
        }
        "export-do" => {
            output
                .exports
                .push(session.export_config.to_export_request());
        }

        other => {
            return Err(format!("unknown action '{other}'"));
        }
    }

    Ok(())
}

fn run_boolean_action(session: &mut Session, op: BoolOp, name: &str) -> Result<(), String> {
    let ids = session.selection().to_vec();
    if ids.len() < 2 {
        return Err(format!(
            "action '{name}' requires at least 2 selected elements (got {})",
            ids.len()
        ));
    }

    let (mut acc, first_ctx) = element_world_path(session.document(), &ids[0])?;
    for id in &ids[1..] {
        let (other, _) = element_world_path(session.document(), id)?;
        acc = boolean_op(&acc, &other, op, GEOM_TOL);
    }

    session.snapshot_for_undo();
    set_element_world_path(
        session.document_mut(),
        &ids[0],
        &acc,
        first_ctx.parent_transform,
    )?;
    for id in &ids[1..] {
        session.document_mut().remove_by_id(id);
    }
    session.set_selection(vec![ids[0].clone()]);
    Ok(())
}

fn apply_unary_path_op<F>(session: &mut Session, op: F) -> Result<(), String>
where
    F: Fn(&Path, &crate::dom_ops::ElementContext) -> Path,
{
    let ids = session.selection().to_vec();
    if ids.is_empty() {
        return Ok(());
    }
    let mut results = Vec::with_capacity(ids.len());
    for id in &ids {
        let (path, ctx) = element_local_path(session.document(), id)?;
        let out_path = op(&path, &ctx);
        results.push((id.clone(), out_path));
    }
    session.snapshot_for_undo();
    for (id, out_path) in results {
        if let Some(elem) = session.document_mut().find_by_id_mut(&id) {
            rewrite_element_as_path(elem, &out_path, true);
        }
    }
    Ok(())
}

fn run_align_action(session: &mut Session, raw_arg: &str) -> Result<(), String> {
    let ids = session.selection().to_vec();
    if ids.is_empty() {
        return Ok(());
    }

    let tokens: Vec<String> = raw_arg
        .split([',', ' '])
        .map(unquote)
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect();

    if tokens.is_empty() {
        return Err("object-align requires an alignment mode".to_string());
    }

    let mut anchor: Option<&str> = None;
    let mut modes: Vec<&str> = Vec::new();
    for tok in &tokens {
        match tok.as_str() {
            "page" => anchor = Some("page"),
            "selection" => anchor = Some("selection"),
            "hcenter" | "vcenter" | "left" | "right" | "top" | "bottom" => {
                modes.push(tok.as_str());
            }
            other => {
                return Err(format!("unknown object-align argument '{other}'"));
            }
        }
    }
    if modes.is_empty() {
        return Err(format!(
            "object-align requires at least one mode (hcenter|vcenter|left|right|top|bottom), got '{raw_arg}'"
        ));
    }

    let effective_anchor = anchor.unwrap_or(if ids.len() > 1 { "selection" } else { "page" });
    let target = match effective_anchor {
        "selection" => selection_visual_bbox(session.document(), &ids),
        _ => session.document().view_box(),
    };
    if target.is_empty() {
        return Ok(());
    }

    let mut deltas: Vec<(String, f64, f64)> = Vec::new();
    for id in &ids {
        let Some(bb) = element_visual_bbox(session.document(), id) else {
            continue;
        };
        let mut dx = 0.0;
        let mut dy = 0.0;
        for &mode in &modes {
            match mode {
                "left" => dx = target.min_x - bb.min_x,
                "right" => dx = target.max_x - bb.max_x,
                "hcenter" => dx = target.center().x - bb.center().x,
                "top" => dy = target.min_y - bb.min_y,
                "bottom" => dy = target.max_y - bb.max_y,
                "vcenter" => dy = target.center().y - bb.center().y,
                _ => {}
            }
        }
        if dx.abs() > 1e-12 || dy.abs() > 1e-12 {
            deltas.push((id.clone(), dx, dy));
        }
    }

    if !deltas.is_empty() {
        session.snapshot_for_undo();
        for (id, dx, dy) in deltas {
            apply_world_transform(session.document_mut(), &id, Transform::translate(dx, dy))?;
        }
    }
    Ok(())
}

fn run_distribute_action(session: &mut Session, raw_arg: &str) -> Result<(), String> {
    let mode = unquote(raw_arg).trim().to_ascii_lowercase();
    if mode != "horizontal" && mode != "vertical" {
        return Err(format!(
            "object-distribute expects 'horizontal' or 'vertical', got '{raw_arg}'"
        ));
    }

    let ids = session.selection().to_vec();
    if ids.len() < 3 {
        return Ok(());
    }

    let mut items: Vec<(String, Rect)> = ids
        .iter()
        .filter_map(|id| element_visual_bbox(session.document(), id).map(|bb| (id.clone(), bb)))
        .collect();
    if items.len() < 3 {
        return Ok(());
    }

    let n = items.len();
    let mut deltas = Vec::new();

    if mode == "horizontal" {
        items.sort_by(|a, b| a.1.min_x.total_cmp(&b.1.min_x));
        let first_min = items[0].1.min_x;
        let last_max = items[n - 1].1.max_x;
        let total_w: f64 = items.iter().map(|(_, bb)| bb.width()).sum();
        let gap = (last_max - first_min - total_w) / ((n - 1) as f64);

        let mut cursor = first_min + items[0].1.width() + gap;
        for (id, bb) in &items[1..n - 1] {
            let dx = cursor - bb.min_x;
            if dx.abs() > 1e-12 {
                deltas.push((id.clone(), dx, 0.0));
            }
            cursor += bb.width() + gap;
        }
    } else {
        items.sort_by(|a, b| a.1.min_y.total_cmp(&b.1.min_y));
        let first_min = items[0].1.min_y;
        let last_max = items[n - 1].1.max_y;
        let total_h: f64 = items.iter().map(|(_, bb)| bb.height()).sum();
        let gap = (last_max - first_min - total_h) / ((n - 1) as f64);

        let mut cursor = first_min + items[0].1.height() + gap;
        for (id, bb) in &items[1..n - 1] {
            let dy = cursor - bb.min_y;
            if dy.abs() > 1e-12 {
                deltas.push((id.clone(), 0.0, dy));
            }
            cursor += bb.height() + gap;
        }
    }

    if !deltas.is_empty() {
        session.snapshot_for_undo();
        for (id, dx, dy) in deltas {
            apply_world_transform(session.document_mut(), &id, Transform::translate(dx, dy))?;
        }
    }
    Ok(())
}
