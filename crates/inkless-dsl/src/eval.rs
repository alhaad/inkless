//! Evaluator for `inkless-dsl`: greenfield SVG authoring, DOM surgery, pipe chains,
//! filters/gradients/swatches, path booleans/LPEs, and strict transactional spatial assertions.

use std::collections::{HashMap, HashSet};

use inkless_actions::{
    apply_world_transform, convert_element_to_path_in_place, duplicate_element_by_id,
    element_local_path, element_visual_bbox, element_world_path, fmt_coord, load_library_svg,
    rewrite_element_as_path, selection_visual_bbox, set_element_world_path, Session,
};
use inkless_geom::{
    boolean_op, chamfer_corners, fillet_corners, mirror_symmetry, offset_path, powerstroke,
    regular_polygon_path, simplify_path, star_path, stroke_to_path as geom_stroke_to_path, BoolOp,
    LineJoin, Path, Point, Rect, Transform,
};
use inkless_svg::{Color, Document, Element, LintIssue, LintSeverity, Node, Paint};

use crate::ast::{BinOp, CallArg, Expr, Span, Stmt, UnaryOp};
use crate::parser::parse_script;

/// Geometry flattening/boolean tolerance in CSS pixels.
const GEOM_TOL: f64 = 0.25;
/// Spatial containment/overlap tolerance in CSS pixels.
const SPATIAL_EPS: f64 = 1e-3;
/// Reserved element ID for the `canvas(..., bg=...)` background rectangle.
const CANVAS_BG_ID: &str = "__canvas_bg";

/// Options controlling [`eval_script`] execution and rollback semantics.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct EvalOptions {
    /// When `true`, any error or failed `assert` cleanly rolls back the [`Session`]
    /// to its pre-eval snapshot and returns `Err`.
    pub strict: bool,
}

impl Default for EvalOptions {
    fn default() -> Self {
        Self { strict: true }
    }
}

/// Summary report returned after evaluating an `inkless-dsl` script.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EvalReport {
    pub created_ids: Vec<String>,
    pub modified_ids: Vec<String>,
    pub deleted_ids: Vec<String>,
    pub assertions_passed: usize,
    pub warnings: Vec<String>,
    pub lint_issues: Vec<LintIssue>,
}

/// Evaluates an `inkless-dsl` script against a transactional [`Session`].
///
/// On success, records a single undo snapshot on `session` representing the state before
/// the script ran. In strict mode (`opts.strict == true`), any parse error, runtime error,
/// or failed `assert` restores `session` cleanly to its pre-eval snapshot.
pub fn eval_script(
    session: &mut Session,
    script: &str,
    opts: EvalOptions,
) -> Result<EvalReport, String> {
    let pre_doc = session.document().clone();
    let pre_sel = session.selection().to_vec();

    let ast = match parse_script(script) {
        Ok(s) => s,
        Err(e) => {
            if opts.strict {
                session.restore_raw(pre_doc, pre_sel);
            }
            return Err(e);
        }
    };

    let mut evaluator = Evaluator::new(session, opts);
    let result = evaluator.run(&ast.stmts);

    match result {
        Ok(()) => {
            let mut report = evaluator.report;
            let final_doc = session.document().clone();
            report.lint_issues = final_doc.lint();
            // Record one clean undo entry for the whole script transaction.
            session.push_undo_snapshot(pre_doc);
            Ok(report)
        }
        Err(err) => {
            if opts.strict {
                session.restore_raw(pre_doc, pre_sel);
            }
            Err(err)
        }
    }
}

#[derive(Clone, Debug)]
enum Value {
    Unit,
    Number(f64),
    Bool(bool),
    Str(String),
    List(Vec<Value>),
    Tuple(Vec<Value>),
    Elements { ids: Vec<String>, explicit_id: bool },
    Canvas,
    BBox(Rect),
}

impl Value {
    fn display_compact(&self) -> String {
        match self {
            Value::Unit => "()".to_string(),
            Value::Number(n) => fmt_coord(*n, 4),
            Value::Bool(b) => b.to_string(),
            Value::Str(s) => format!("\"{s}\""),
            Value::List(xs) => {
                let inner: Vec<String> = xs.iter().map(Value::display_compact).collect();
                format!("[{}]", inner.join(", "))
            }
            Value::Tuple(xs) => {
                let inner: Vec<String> = xs.iter().map(Value::display_compact).collect();
                format!("({})", inner.join(", "))
            }
            Value::Elements { ids, .. } => format!("Elements([{}])", ids.join(", ")),
            Value::Canvas => "canvas".to_string(),
            Value::BBox(r) => format!(
                "BBox(x={}, y={}, w={}, h={})",
                fmt_coord(r.min_x, 2),
                fmt_coord(r.min_y, 2),
                fmt_coord(r.width(), 2),
                fmt_coord(r.height(), 2)
            ),
        }
    }
}

struct EvaluatedArgs {
    positional: Vec<Value>,
    named: HashMap<String, Value>,
}

impl EvaluatedArgs {
    fn get_named(&self, keys: &[&str]) -> Option<&Value> {
        for k in keys {
            if let Some(v) = self.named.get(*k) {
                return Some(v);
            }
        }
        None
    }

    fn named_num(&self, keys: &[&str], ctx: &str) -> Result<Option<f64>, String> {
        match self.get_named(keys) {
            Some(v) => Ok(Some(as_number(v, ctx)?)),
            None => Ok(None),
        }
    }

    fn named_str(&self, keys: &[&str], ctx: &str) -> Result<Option<String>, String> {
        match self.get_named(keys) {
            Some(v) => Ok(Some(as_string(v, ctx)?)),
            None => Ok(None),
        }
    }

    fn named_bool(&self, keys: &[&str], ctx: &str) -> Result<Option<bool>, String> {
        match self.get_named(keys) {
            Some(v) => Ok(Some(as_bool(v, ctx)?)),
            None => Ok(None),
        }
    }

    fn named_point(&self, keys: &[&str], ctx: &str) -> Result<Option<(f64, f64)>, String> {
        match self.get_named(keys) {
            Some(v) => Ok(Some(as_point_pair(v, ctx)?)),
            None => Ok(None),
        }
    }
}

struct Evaluator<'a> {
    session: &'a mut Session,
    opts: EvalOptions,
    vars: HashMap<String, Value>,
    swatches: HashMap<String, String>,
    active_layer_id: Option<String>,
    group_stack: Vec<String>,
    stmt_created: HashSet<String>,
    report: EvalReport,
}

impl<'a> Evaluator<'a> {
    fn new(session: &'a mut Session, opts: EvalOptions) -> Self {
        Self {
            session,
            opts,
            vars: HashMap::new(),
            swatches: HashMap::new(),
            active_layer_id: None,
            group_stack: Vec::new(),
            stmt_created: HashSet::new(),
            report: EvalReport::default(),
        }
    }

    fn run(&mut self, stmts: &[Stmt]) -> Result<(), String> {
        for stmt in stmts {
            self.stmt_created.clear();
            self.exec_stmt(stmt)?;
        }
        Ok(())
    }

    fn exec_stmt(&mut self, stmt: &Stmt) -> Result<(), String> {
        match stmt {
            Stmt::Assign { name, expr, .. } => {
                let mut val = self.eval_expr(expr)?;
                // Auto-assign variable name as element ID for newly created single elements
                // unless `| id(...)` was explicitly used.
                if let Value::Elements {
                    ref mut ids,
                    explicit_id,
                } = val
                {
                    if !explicit_id && ids.len() == 1 && self.stmt_created.contains(&ids[0]) {
                        let old_id = ids[0].clone();
                        if old_id != *name && self.session.document().find_by_id(name).is_none() {
                            if let Some(el) = self.session.document_mut().find_by_id_mut(&old_id) {
                                el.set_id(name.clone());
                            }
                            self.rename_tracked_id(&old_id, name);
                            ids[0] = name.clone();
                        }
                    }
                }
                self.vars.insert(name.clone(), val);
                Ok(())
            }
            Stmt::Assert {
                cond,
                message,
                span,
            } => self.exec_assert(cond, message.as_ref(), *span),
            Stmt::Expr { expr, .. } => {
                let _ = self.eval_expr(expr)?;
                Ok(())
            }
        }
    }

    fn rename_tracked_id(&mut self, old_id: &str, new_id: &str) {
        for id in &mut self.report.created_ids {
            if id == old_id {
                *id = new_id.to_string();
            }
        }
        for id in &mut self.report.modified_ids {
            if id == old_id {
                *id = new_id.to_string();
            }
        }
        if self.stmt_created.remove(old_id) {
            self.stmt_created.insert(new_id.to_string());
        }
    }

    fn mark_created(&mut self, id: String) {
        self.stmt_created.insert(id.clone());
        if !self.report.created_ids.contains(&id) {
            self.report.created_ids.push(id);
        }
    }

    fn mark_modified(&mut self, id: &str) {
        if !self.report.created_ids.iter().any(|c| c == id)
            && !self.report.modified_ids.iter().any(|m| m == id)
        {
            self.report.modified_ids.push(id.to_string());
        }
    }

    fn mark_deleted(&mut self, id: &str) {
        if !self.report.deleted_ids.iter().any(|d| d == id) {
            self.report.deleted_ids.push(id.to_string());
        }
    }

    fn append_to_active_container(&mut self, elem: Element) {
        let parent_id = self
            .group_stack
            .last()
            .cloned()
            .or_else(|| self.active_layer_id.clone());
        if let Some(pid) = parent_id {
            if let Some(parent) = self.session.document_mut().find_by_id_mut(&pid) {
                parent.push_child(elem);
                return;
            }
        }
        self.session.document_mut().root.push_child(elem);
    }

    fn resolve_swatch(&self, raw: &str) -> Result<String, String> {
        let trimmed = raw.trim();
        if let Some(token) = trimmed.strip_prefix('$') {
            self.swatches
                .get(token)
                .cloned()
                .ok_or_else(|| format!("unknown swatch '${token}'"))
        } else {
            Ok(trimmed.to_string())
        }
    }

    fn eval_args(&mut self, args: &[CallArg]) -> Result<EvaluatedArgs, String> {
        let mut positional = Vec::new();
        let mut named = HashMap::new();
        for arg in args {
            let val = self.eval_expr(&arg.value)?;
            if let Some(ref k) = arg.name {
                named.insert(k.clone(), val);
            } else {
                positional.push(val);
            }
        }
        Ok(EvaluatedArgs { positional, named })
    }

    fn eval_expr(&mut self, expr: &Expr) -> Result<Value, String> {
        match expr {
            Expr::Number(n, _) => Ok(Value::Number(*n)),
            Expr::Bool(b, _) => Ok(Value::Bool(*b)),
            Expr::Str(s, _) => Ok(Value::Str(s.clone())),
            Expr::Ident(name, span) => {
                if name == "canvas" {
                    return Ok(Value::Canvas);
                }
                if let Some(v) = self.vars.get(name) {
                    return Ok(v.clone());
                }
                Err(format!(
                    "undefined identifier '{name}' at {}:{}",
                    span.line, span.col
                ))
            }
            Expr::List(items, _) => {
                let mut out = Vec::with_capacity(items.len());
                for item in items {
                    out.push(self.eval_expr(item)?);
                }
                Ok(Value::List(out))
            }
            Expr::Tuple(items, _) => {
                let mut out = Vec::with_capacity(items.len());
                for item in items {
                    out.push(self.eval_expr(item)?);
                }
                Ok(Value::Tuple(out))
            }
            Expr::Unary { op, expr, span } => {
                let v = self.eval_expr(expr)?;
                match op {
                    UnaryOp::Neg => {
                        let n = as_number(&v, &format!("unary '-' at {}:{}", span.line, span.col))?;
                        Ok(Value::Number(-n))
                    }
                    UnaryOp::Not => {
                        let b = as_bool(&v, &format!("unary '!' at {}:{}", span.line, span.col))?;
                        Ok(Value::Bool(!b))
                    }
                }
            }
            Expr::Binary { op, lhs, rhs, span } => {
                // Short-circuit logical ops
                if *op == BinOp::And {
                    let l = as_bool(
                        &self.eval_expr(lhs)?,
                        &format!("'&&' at {}:{}", span.line, span.col),
                    )?;
                    if !l {
                        return Ok(Value::Bool(false));
                    }
                    let r = as_bool(
                        &self.eval_expr(rhs)?,
                        &format!("'&&' at {}:{}", span.line, span.col),
                    )?;
                    return Ok(Value::Bool(r));
                }
                if *op == BinOp::Or {
                    let l = as_bool(
                        &self.eval_expr(lhs)?,
                        &format!("'||' at {}:{}", span.line, span.col),
                    )?;
                    if l {
                        return Ok(Value::Bool(true));
                    }
                    let r = as_bool(
                        &self.eval_expr(rhs)?,
                        &format!("'||' at {}:{}", span.line, span.col),
                    )?;
                    return Ok(Value::Bool(r));
                }

                let lv = self.eval_expr(lhs)?;
                let rv = self.eval_expr(rhs)?;
                eval_binary_values(*op, &lv, &rv, *span)
            }
            Expr::Member {
                object,
                field,
                span,
            } => {
                let obj = self.eval_expr(object)?;
                let rect = match obj {
                    Value::BBox(r) => r,
                    Value::Canvas => self.session.document().view_box(),
                    other => {
                        return Err(format!(
                            "cannot access field '.{field}' on {} at {}:{}",
                            other.display_compact(),
                            span.line,
                            span.col
                        ));
                    }
                };
                let val = match field.as_str() {
                    "x" | "min_x" => rect.min_x,
                    "y" | "min_y" => rect.min_y,
                    "w" | "width" => rect.width(),
                    "h" | "height" => rect.height(),
                    "max_x" => rect.max_x,
                    "max_y" => rect.max_y,
                    "cx" => rect.center().x,
                    "cy" => rect.center().y,
                    other => {
                        return Err(format!(
                            "unknown bbox/canvas property '.{other}' at {}:{}",
                            span.line, span.col
                        ));
                    }
                };
                Ok(Value::Number(val))
            }
            Expr::Call { name, args, span } => self.eval_call(name, args, *span),
            Expr::Pipe {
                lhs,
                op_name,
                args,
                span,
            } => {
                let target = self.eval_expr(lhs)?;
                self.eval_pipe(target, op_name, args, *span)
            }
        }
    }

    fn exec_assert(
        &mut self,
        cond: &Expr,
        msg_expr: Option<&Expr>,
        span: Span,
    ) -> Result<(), String> {
        let custom_msg = match msg_expr {
            Some(m) => {
                let v = self.eval_expr(m)?;
                Some(match v {
                    Value::Str(s) => s,
                    other => other.display_compact(),
                })
            }
            None => None,
        };

        let (passed, detail) = self.eval_assert_condition(cond)?;
        if passed {
            self.report.assertions_passed += 1;
            return Ok(());
        }

        let full_msg = match custom_msg {
            Some(m) => format!(
                "assertion failed at {}:{}: {m} ({detail})",
                span.line, span.col
            ),
            None => format!("assertion failed at {}:{}: {detail}", span.line, span.col),
        };

        if self.opts.strict {
            Err(full_msg)
        } else {
            self.report.warnings.push(full_msg);
            Ok(())
        }
    }

    fn eval_assert_condition(&mut self, cond: &Expr) -> Result<(bool, String), String> {
        // Rich diagnostics for binary comparisons
        if let Expr::Binary { op, lhs, rhs, span } = cond {
            if matches!(
                op,
                BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge
            ) {
                let lv = self.eval_expr(lhs)?;
                let rv = self.eval_expr(rhs)?;
                let res = eval_binary_values(*op, &lv, &rv, *span)?;
                let passed = as_bool(&res, "assert")?;
                let detail = format!(
                    "expected {} {} {}",
                    lv.display_compact(),
                    op.as_str(),
                    rv.display_compact()
                );
                return Ok((passed, detail));
            }
        }

        // Rich diagnostics for spatial/lint built-in calls
        if let Expr::Call { name, args, span } = cond {
            match name.as_str() {
                "inside" => {
                    let ev = self.eval_args(args)?;
                    if ev.positional.len() != 2 {
                        return Err(format!(
                            "inside() expects 2 arguments at {}:{}",
                            span.line, span.col
                        ));
                    }
                    let inner = self.resolve_target_rect(&ev.positional[0], "inside")?;
                    let outer = self.resolve_target_rect(&ev.positional[1], "inside")?;
                    let ok = rect_inside(inner, outer);
                    let detail = format!(
                        "inside check failed: elem={} not inside container={}",
                        Value::BBox(inner).display_compact(),
                        Value::BBox(outer).display_compact()
                    );
                    return Ok((ok, detail));
                }
                "overlaps" | "no_overlap" => {
                    let ev = self.eval_args(args)?;
                    if ev.positional.len() != 2 {
                        return Err(format!(
                            "{name}() expects 2 arguments at {}:{}",
                            span.line, span.col
                        ));
                    }
                    let a = self.resolve_target_rect(&ev.positional[0], name)?;
                    let b = self.resolve_target_rect(&ev.positional[1], name)?;
                    let ov = rects_overlap(a, b);
                    let ok = if name == "overlaps" { ov } else { !ov };
                    let detail = format!(
                        "{name} check failed: a={}, b={}",
                        Value::BBox(a).display_compact(),
                        Value::BBox(b).display_compact()
                    );
                    return Ok((ok, detail));
                }
                "lint_clean" => {
                    let issues = self.session.document().lint();
                    let bad: Vec<String> = issues
                        .iter()
                        .filter(|i| {
                            matches!(i.severity, LintSeverity::Error | LintSeverity::Warning)
                        })
                        .map(|i| format!("{}: {}", i.code, i.message))
                        .collect();
                    let ok = bad.is_empty();
                    let detail = format!("lint issues found: [{}]", bad.join("; "));
                    return Ok((ok, detail));
                }
                _ => {}
            }
        }

        let val = self.eval_expr(cond)?;
        let passed = as_bool(&val, "assert condition")?;
        Ok((
            passed,
            format!("condition evaluated to {}", val.display_compact()),
        ))
    }

    // =========================================================================
    // Built-in functions & constructors
    // =========================================================================

    fn eval_call(&mut self, name: &str, raw_args: &[CallArg], span: Span) -> Result<Value, String> {
        let args = self.eval_args(raw_args)?;
        match name {
            // ---- Document & Layer Commands ----
            "canvas" => self.fn_canvas(&args),
            "use_base" => self.fn_use_base(&args),
            "layer" => self.fn_layer(&args),
            "group" => self.fn_group(&args),
            "end_group" => {
                if self.group_stack.pop().is_none() {
                    self.report
                        .warnings
                        .push("end_group() called with no active group".to_string());
                }
                Ok(Value::Unit)
            }
            "swatch" => self.fn_swatch(&args),
            "linear_grad" => self.fn_linear_grad(&args),
            "radial_grad" => self.fn_radial_grad(&args),
            "fit_canvas" => self.fn_fit_canvas(&args),

            // ---- Shape & Text Constructors ----
            "rect" => self.fn_rect(&args),
            "circle" => self.fn_circle(&args),
            "ellipse" => self.fn_ellipse(&args),
            "line" => self.fn_line(&args),
            "polygon" => self.fn_poly(&args, true),
            "polyline" => self.fn_poly(&args, false),
            "star" => self.fn_star(&args),
            "regpoly" => self.fn_regpoly(&args),
            "path" => self.fn_path(&args),
            "text" => self.fn_text(&args),

            // ---- DOM Surgery ----
            "select" => self.fn_select(&args),
            "delete" => self.fn_delete(&args),
            "duplicate" => self.fn_duplicate(&args),

            // ---- Spatial Queries & Assertions ----
            "bbox" => self.fn_bbox(&args),
            "inside" => self.fn_inside(&args),
            "overlaps" => self.fn_overlaps(&args, false),
            "no_overlap" => self.fn_overlaps(&args, true),
            "contrast" => self.fn_contrast(&args),
            "lint_clean" => {
                let issues = self.session.document().lint();
                let clean = !issues
                    .iter()
                    .any(|i| matches!(i.severity, LintSeverity::Error | LintSeverity::Warning));
                Ok(Value::Bool(clean))
            }

            other => Err(format!(
                "unknown function '{other}' at {}:{}",
                span.line, span.col
            )),
        }
    }

    fn fn_canvas(&mut self, args: &EvaluatedArgs) -> Result<Value, String> {
        let w = if let Some(w) = args.named_num(&["w", "width"], "canvas")? {
            w
        } else if let Some(v) = args.positional.first() {
            as_number(v, "canvas width")?
        } else {
            800.0
        };
        let h = if let Some(h) = args.named_num(&["h", "height"], "canvas")? {
            h
        } else if let Some(v) = args.positional.get(1) {
            as_number(v, "canvas height")?
        } else {
            600.0
        };
        let bg = if let Some(s) = args.named_str(&["bg", "background"], "canvas")? {
            Some(self.resolve_swatch(&s)?)
        } else if let Some(v) = args.positional.get(2) {
            let s = as_string(v, "canvas bg")?;
            Some(self.resolve_swatch(&s)?)
        } else {
            None
        };

        let font = args.named_str(&["font", "font_family"], "canvas")?;

        if w <= 0.0 || h <= 0.0 {
            return Err(format!("canvas dimensions must be positive (got {w}x{h})"));
        }

        let vb = Rect::from_xywh(0.0, 0.0, w, h);
        self.session.document_mut().set_canvas(w, h, vb);
        if let Some(f) = font {
            self.session
                .document_mut()
                .root
                .set_attr("font-family", normalize_font_family(&f));
        }

        if let Some(bg_color) = bg {
            if let Some(existing) = self.session.document_mut().find_by_id_mut(CANVAS_BG_ID) {
                existing.set_attr("x", "0");
                existing.set_attr("y", "0");
                existing.set_attr("width", fmt_coord(w, 4));
                existing.set_attr("height", fmt_coord(h, 4));
                existing.set_style_prop("fill", &bg_color);
            } else {
                let mut bg_rect = Element::new("rect");
                bg_rect.set_id(CANVAS_BG_ID);
                bg_rect.set_attr("x", "0");
                bg_rect.set_attr("y", "0");
                bg_rect.set_attr("width", fmt_coord(w, 4));
                bg_rect.set_attr("height", fmt_coord(h, 4));
                bg_rect.set_attr("fill", bg_color);

                // Insert right after <defs> / <style> / <sodipodi:namedview> so it sits behind all layers
                let root = &mut self.session.document_mut().root;
                let insert_idx = root
                    .children
                    .iter()
                    .take_while(|n| match n {
                        Node::Element(el) => matches!(
                            el.tag.as_str(),
                            "defs" | "style" | "metadata" | "title" | "desc" | "sodipodi:namedview"
                        ),
                        Node::Text(_) => false,
                    })
                    .count();
                root.children.insert(insert_idx, Node::Element(bg_rect));
            }
        }

        Ok(Value::Canvas)
    }

    fn fn_use_base(&mut self, args: &EvaluatedArgs) -> Result<Value, String> {
        let id = if let Some(v) = args.positional.first() {
            as_string(v, "use_base id")?
        } else if let Some(s) = args.named_str(&["id", "name"], "use_base")? {
            s
        } else {
            return Err(
                "use_base() requires a library item id (e.g. \"maps/india_political\")".to_string(),
            );
        };
        let (_, raw) = load_library_svg(&id)?;
        let doc =
            Document::parse(&raw).map_err(|e| format!("failed to parse base SVG '{id}': {e}"))?;
        self.session.restore_raw(doc, Vec::new());
        self.active_layer_id = None;
        self.group_stack.clear();
        Ok(Value::Canvas)
    }

    fn fn_layer(&mut self, args: &EvaluatedArgs) -> Result<Value, String> {
        let label = if let Some(v) = args.positional.first() {
            as_string(v, "layer name")?
        } else if let Some(s) = args.named_str(&["name", "label"], "layer")? {
            s
        } else {
            return Err("layer() requires a name".to_string());
        };
        let explicit_id = args.named_str(&["id"], "layer")?;

        self.group_stack.clear();

        // Reuse existing layer if matching ID or label exists
        if let Some(ref target_id) = explicit_id {
            if self.session.document().find_by_id(target_id).is_some() {
                self.active_layer_id = Some(target_id.clone());
                return Ok(Value::Elements {
                    ids: vec![target_id.clone()],
                    explicit_id: true,
                });
            }
        } else if let Some((existing_id, _)) = self
            .session
            .document()
            .layers()
            .into_iter()
            .find(|(_, l)| l == &label)
        {
            if !existing_id.is_empty() {
                self.active_layer_id = Some(existing_id.clone());
                return Ok(Value::Elements {
                    ids: vec![existing_id],
                    explicit_id: false,
                });
            }
        }

        let id = explicit_id
            .clone()
            .unwrap_or_else(|| self.session.document().next_unique_id("layer"));
        let mut g = Element::new("g");
        g.set_id(id.clone());
        g.set_attr("inkscape:groupmode", "layer");
        g.set_attr("inkscape:label", label);
        self.session.document_mut().root.push_child(g);
        self.active_layer_id = Some(id.clone());
        self.mark_created(id.clone());

        Ok(Value::Elements {
            ids: vec![id],
            explicit_id: explicit_id.is_some(),
        })
    }

    fn fn_group(&mut self, args: &EvaluatedArgs) -> Result<Value, String> {
        let label = if let Some(v) = args.positional.first() {
            Some(as_string(v, "group name")?)
        } else {
            args.named_str(&["name", "label"], "group")?
        };
        let explicit_id = args.named_str(&["id"], "group")?;
        let id = explicit_id
            .clone()
            .unwrap_or_else(|| self.session.document().next_unique_id("group"));

        let mut g = Element::new("g");
        g.set_id(id.clone());
        if let Some(lbl) = label {
            g.set_attr("inkscape:label", lbl);
        }
        self.append_to_active_container(g);
        self.group_stack.push(id.clone());
        self.mark_created(id.clone());

        Ok(Value::Elements {
            ids: vec![id],
            explicit_id: explicit_id.is_some(),
        })
    }

    fn fn_swatch(&mut self, args: &EvaluatedArgs) -> Result<Value, String> {
        let name = if let Some(v) = args.positional.first() {
            as_string(v, "swatch name")?
        } else if let Some(s) = args.named_str(&["name"], "swatch")? {
            s
        } else {
            return Err("swatch() requires (name, color)".to_string());
        };
        let color_raw = if let Some(v) = args.positional.get(1) {
            as_string(v, "swatch color")?
        } else if let Some(s) = args.named_str(&["color", "value"], "swatch")? {
            s
        } else {
            return Err("swatch() requires a color string".to_string());
        };
        let resolved = self.resolve_swatch(&color_raw)?;
        let clean_name = name
            .trim()
            .strip_prefix('$')
            .unwrap_or(name.trim())
            .to_string();
        self.swatches.insert(clean_name, resolved);
        Ok(Value::Unit)
    }

    fn fn_linear_grad(&mut self, args: &EvaluatedArgs) -> Result<Value, String> {
        let id = if let Some(v) = args.positional.first() {
            as_string(v, "linear_grad id")?
        } else if let Some(s) = args.named_str(&["id"], "linear_grad")? {
            s
        } else {
            return Err("linear_grad() requires an id".to_string());
        };
        let x1 = args.named_num(&["x1"], "linear_grad")?.unwrap_or(0.0);
        let y1 = args.named_num(&["y1"], "linear_grad")?.unwrap_or(0.0);
        let x2 = args.named_num(&["x2"], "linear_grad")?.unwrap_or(1.0);
        let y2 = args.named_num(&["y2"], "linear_grad")?.unwrap_or(0.0);
        let stops_val = args
            .get_named(&["stops"])
            .or_else(|| args.positional.get(1))
            .ok_or_else(|| "linear_grad() requires stops=[(offset, color), ...]".to_string())?;
        let stop_elems = self.build_gradient_stops(stops_val)?;

        let mut grad = Element::new("linearGradient");
        grad.set_id(id.clone());
        grad.set_attr("x1", fmt_coord(x1, 4));
        grad.set_attr("y1", fmt_coord(y1, 4));
        grad.set_attr("x2", fmt_coord(x2, 4));
        grad.set_attr("y2", fmt_coord(y2, 4));
        if let Some(units) = args.named_str(&["units", "gradientUnits"], "linear_grad")? {
            grad.set_attr("gradientUnits", units);
        }
        for s in stop_elems {
            grad.push_child(s);
        }
        upsert_def_element(self.session.document_mut(), &id, grad);
        Ok(Value::Str(format!("url(#{id})")))
    }

    fn fn_radial_grad(&mut self, args: &EvaluatedArgs) -> Result<Value, String> {
        let id = if let Some(v) = args.positional.first() {
            as_string(v, "radial_grad id")?
        } else if let Some(s) = args.named_str(&["id"], "radial_grad")? {
            s
        } else {
            return Err("radial_grad() requires an id".to_string());
        };
        let cx = args.named_num(&["cx"], "radial_grad")?.unwrap_or(0.5);
        let cy = args.named_num(&["cy"], "radial_grad")?.unwrap_or(0.5);
        let r = args.named_num(&["r"], "radial_grad")?.unwrap_or(0.5);
        let fx = args.named_num(&["fx"], "radial_grad")?;
        let fy = args.named_num(&["fy"], "radial_grad")?;
        let stops_val = args
            .get_named(&["stops"])
            .or_else(|| args.positional.get(1))
            .ok_or_else(|| "radial_grad() requires stops=[(offset, color), ...]".to_string())?;
        let stop_elems = self.build_gradient_stops(stops_val)?;

        let mut grad = Element::new("radialGradient");
        grad.set_id(id.clone());
        grad.set_attr("cx", fmt_coord(cx, 4));
        grad.set_attr("cy", fmt_coord(cy, 4));
        grad.set_attr("r", fmt_coord(r, 4));
        if let Some(fx_v) = fx {
            grad.set_attr("fx", fmt_coord(fx_v, 4));
        }
        if let Some(fy_v) = fy {
            grad.set_attr("fy", fmt_coord(fy_v, 4));
        }
        if let Some(units) = args.named_str(&["units", "gradientUnits"], "radial_grad")? {
            grad.set_attr("gradientUnits", units);
        }
        for s in stop_elems {
            grad.push_child(s);
        }
        upsert_def_element(self.session.document_mut(), &id, grad);
        Ok(Value::Str(format!("url(#{id})")))
    }

    fn build_gradient_stops(&self, val: &Value) -> Result<Vec<Element>, String> {
        let items = match val {
            Value::List(xs) => xs,
            other => {
                return Err(format!(
                    "gradient stops must be a list of (offset, color) tuples, got {}",
                    other.display_compact()
                ));
            }
        };
        let mut stops = Vec::with_capacity(items.len());
        for item in items {
            let parts = match item {
                Value::Tuple(xs) | Value::List(xs) => xs,
                other => {
                    return Err(format!(
                        "gradient stop must be (offset, color[, opacity]), got {}",
                        other.display_compact()
                    ));
                }
            };
            if parts.len() < 2 {
                return Err("gradient stop requires at least (offset, color)".to_string());
            }
            let offset = as_number(&parts[0], "gradient stop offset")?;
            let color_raw = as_string(&parts[1], "gradient stop color")?;
            let color_str = self.resolve_swatch(&color_raw)?;
            let mut stop = Element::new("stop");
            stop.set_attr("offset", fmt_coord(offset, 4));
            if let Some(c) = Color::parse(&color_str) {
                let opaque = Color::rgb(c.r, c.g, c.b).to_hex();
                stop.set_attr("stop-color", opaque);
                let mut op = (c.a as f64) / 255.0;
                if let Some(extra) = parts.get(2) {
                    op *= as_number(extra, "gradient stop opacity")?.clamp(0.0, 1.0);
                }
                if (op - 1.0).abs() > 1e-4 {
                    stop.set_attr("stop-opacity", fmt_coord(op, 4));
                }
            } else {
                stop.set_attr("stop-color", color_str);
                if let Some(extra) = parts.get(2) {
                    let op = as_number(extra, "gradient stop opacity")?.clamp(0.0, 1.0);
                    stop.set_attr("stop-opacity", fmt_coord(op, 4));
                }
            }
            stops.push(stop);
        }
        Ok(stops)
    }

    fn fn_fit_canvas(&mut self, args: &EvaluatedArgs) -> Result<Value, String> {
        let pad = args
            .named_num(&["pad", "padding"], "fit_canvas")?
            .or_else(|| {
                args.positional
                    .first()
                    .and_then(|v| as_number(v, "pad").ok())
            })
            .unwrap_or(0.0);

        let mut bb = Rect::empty();
        for geom in self.session.document().query_all() {
            if geom.id == CANVAS_BG_ID || geom.visual_bbox.is_empty() {
                continue;
            }
            bb = bb.union(geom.visual_bbox);
        }
        if !bb.is_empty() {
            let expanded = bb.expand(pad);
            self.session
                .document_mut()
                .set_canvas(expanded.width(), expanded.height(), expanded);
            if let Some(bg) = self.session.document_mut().find_by_id_mut(CANVAS_BG_ID) {
                bg.set_attr("x", fmt_coord(expanded.min_x, 4));
                bg.set_attr("y", fmt_coord(expanded.min_y, 4));
                bg.set_attr("width", fmt_coord(expanded.width(), 4));
                bg.set_attr("height", fmt_coord(expanded.height(), 4));
            }
        }
        Ok(Value::Canvas)
    }

    fn fn_rect(&mut self, args: &EvaluatedArgs) -> Result<Value, String> {
        let at = args.named_point(&["at"], "rect")?;
        let (x, y, w, h, pos_rx, pos_ry) = if at.is_some() || args.positional.len() == 2 {
            let (ax, ay) = at.unwrap_or((0.0, 0.0));
            let w = args
                .positional
                .first()
                .map(|v| as_number(v, "rect w"))
                .transpose()?
                .or(args.named_num(&["w", "width"], "rect")?)
                .ok_or_else(|| "rect() requires width".to_string())?;
            let h = args
                .positional
                .get(1)
                .map(|v| as_number(v, "rect h"))
                .transpose()?
                .or(args.named_num(&["h", "height"], "rect")?)
                .ok_or_else(|| "rect() requires height".to_string())?;
            (ax, ay, w, h, None, None)
        } else if args.positional.len() >= 4 {
            let x = as_number(&args.positional[0], "rect x")?;
            let y = as_number(&args.positional[1], "rect y")?;
            let w = as_number(&args.positional[2], "rect w")?;
            let h = as_number(&args.positional[3], "rect h")?;
            let rx = args
                .positional
                .get(4)
                .map(|v| as_number(v, "rect rx"))
                .transpose()?;
            let ry = args
                .positional
                .get(5)
                .map(|v| as_number(v, "rect ry"))
                .transpose()?;
            (x, y, w, h, rx, ry)
        } else if args.positional.is_empty() {
            let x = args.named_num(&["x"], "rect")?.unwrap_or(0.0);
            let y = args.named_num(&["y"], "rect")?.unwrap_or(0.0);
            let w = args
                .named_num(&["w", "width"], "rect")?
                .ok_or_else(|| "rect() requires width".to_string())?;
            let h = args
                .named_num(&["h", "height"], "rect")?
                .ok_or_else(|| "rect() requires height".to_string())?;
            (x, y, w, h, None, None)
        } else {
            return Err("rect() expects (x, y, w, h[, rx, ry]) or (w, h, at=(x, y))".to_string());
        };

        let rx = args.named_num(&["rx"], "rect")?.or(pos_rx).unwrap_or(0.0);
        let ry = args.named_num(&["ry"], "rect")?.or(pos_ry);

        let id = self.session.document().next_unique_id("rect");
        let mut el = Element::new("rect");
        el.set_id(id.clone());
        el.set_attr("x", fmt_coord(x, 4));
        el.set_attr("y", fmt_coord(y, 4));
        el.set_attr("width", fmt_coord(w, 4));
        el.set_attr("height", fmt_coord(h, 4));
        if rx > 0.0 {
            el.set_attr("rx", fmt_coord(rx, 4));
        }
        if let Some(ry_v) = ry {
            if ry_v > 0.0 {
                el.set_attr("ry", fmt_coord(ry_v, 4));
            }
        }
        self.append_to_active_container(el);
        self.mark_created(id.clone());
        Ok(Value::Elements {
            ids: vec![id],
            explicit_id: false,
        })
    }

    fn fn_circle(&mut self, args: &EvaluatedArgs) -> Result<Value, String> {
        let at = args.named_point(&["at"], "circle")?;
        let (cx, cy, r) = if at.is_some() || args.positional.len() == 1 {
            let (ax, ay) = at.unwrap_or((
                args.named_num(&["cx", "x"], "circle")?.unwrap_or(0.0),
                args.named_num(&["cy", "y"], "circle")?.unwrap_or(0.0),
            ));
            let r = args
                .positional
                .first()
                .map(|v| as_number(v, "circle r"))
                .transpose()?
                .or(args.named_num(&["r", "radius"], "circle")?)
                .ok_or_else(|| "circle() requires radius".to_string())?;
            (ax, ay, r)
        } else if args.positional.len() == 3 {
            (
                as_number(&args.positional[0], "circle cx")?,
                as_number(&args.positional[1], "circle cy")?,
                as_number(&args.positional[2], "circle r")?,
            )
        } else if args.positional.is_empty() {
            (
                args.named_num(&["cx", "x"], "circle")?.unwrap_or(0.0),
                args.named_num(&["cy", "y"], "circle")?.unwrap_or(0.0),
                args.named_num(&["r", "radius"], "circle")?
                    .ok_or_else(|| "circle() requires radius".to_string())?,
            )
        } else {
            return Err("circle() expects (cx, cy, r) or (r, at=(cx, cy))".to_string());
        };

        let id = self.session.document().next_unique_id("circle");
        let mut el = Element::new("circle");
        el.set_id(id.clone());
        el.set_attr("cx", fmt_coord(cx, 4));
        el.set_attr("cy", fmt_coord(cy, 4));
        el.set_attr("r", fmt_coord(r, 4));
        self.append_to_active_container(el);
        self.mark_created(id.clone());
        Ok(Value::Elements {
            ids: vec![id],
            explicit_id: false,
        })
    }

    fn fn_ellipse(&mut self, args: &EvaluatedArgs) -> Result<Value, String> {
        let at = args.named_point(&["at"], "ellipse")?;
        let (cx, cy, rx, ry) = if at.is_some() || args.positional.len() == 2 {
            let (ax, ay) = at.unwrap_or((
                args.named_num(&["cx", "x"], "ellipse")?.unwrap_or(0.0),
                args.named_num(&["cy", "y"], "ellipse")?.unwrap_or(0.0),
            ));
            let rx = args
                .positional
                .first()
                .map(|v| as_number(v, "ellipse rx"))
                .transpose()?
                .or(args.named_num(&["rx"], "ellipse")?)
                .ok_or_else(|| "ellipse() requires rx".to_string())?;
            let ry = args
                .positional
                .get(1)
                .map(|v| as_number(v, "ellipse ry"))
                .transpose()?
                .or(args.named_num(&["ry"], "ellipse")?)
                .ok_or_else(|| "ellipse() requires ry".to_string())?;
            (ax, ay, rx, ry)
        } else if args.positional.len() == 4 {
            (
                as_number(&args.positional[0], "ellipse cx")?,
                as_number(&args.positional[1], "ellipse cy")?,
                as_number(&args.positional[2], "ellipse rx")?,
                as_number(&args.positional[3], "ellipse ry")?,
            )
        } else if args.positional.is_empty() {
            (
                args.named_num(&["cx", "x"], "ellipse")?.unwrap_or(0.0),
                args.named_num(&["cy", "y"], "ellipse")?.unwrap_or(0.0),
                args.named_num(&["rx"], "ellipse")?
                    .ok_or_else(|| "ellipse() requires rx".to_string())?,
                args.named_num(&["ry"], "ellipse")?
                    .ok_or_else(|| "ellipse() requires ry".to_string())?,
            )
        } else {
            return Err("ellipse() expects (cx, cy, rx, ry) or (rx, ry, at=(cx, cy))".to_string());
        };

        let id = self.session.document().next_unique_id("ellipse");
        let mut el = Element::new("ellipse");
        el.set_id(id.clone());
        el.set_attr("cx", fmt_coord(cx, 4));
        el.set_attr("cy", fmt_coord(cy, 4));
        el.set_attr("rx", fmt_coord(rx, 4));
        el.set_attr("ry", fmt_coord(ry, 4));
        self.append_to_active_container(el);
        self.mark_created(id.clone());
        Ok(Value::Elements {
            ids: vec![id],
            explicit_id: false,
        })
    }

    fn fn_line(&mut self, args: &EvaluatedArgs) -> Result<Value, String> {
        let (x1, y1, x2, y2) = if args.positional.len() == 4 {
            (
                as_number(&args.positional[0], "line x1")?,
                as_number(&args.positional[1], "line y1")?,
                as_number(&args.positional[2], "line x2")?,
                as_number(&args.positional[3], "line y2")?,
            )
        } else if args.positional.len() == 2 {
            let (p1x, p1y) = as_point_pair(&args.positional[0], "line p1")?;
            let (p2x, p2y) = as_point_pair(&args.positional[1], "line p2")?;
            (p1x, p1y, p2x, p2y)
        } else if args.positional.is_empty() {
            (
                args.named_num(&["x1"], "line")?.unwrap_or(0.0),
                args.named_num(&["y1"], "line")?.unwrap_or(0.0),
                args.named_num(&["x2"], "line")?.unwrap_or(0.0),
                args.named_num(&["y2"], "line")?.unwrap_or(0.0),
            )
        } else {
            return Err("line() expects (x1, y1, x2, y2)".to_string());
        };

        let id = self.session.document().next_unique_id("line");
        let mut el = Element::new("line");
        el.set_id(id.clone());
        el.set_attr("x1", fmt_coord(x1, 4));
        el.set_attr("y1", fmt_coord(y1, 4));
        el.set_attr("x2", fmt_coord(x2, 4));
        el.set_attr("y2", fmt_coord(y2, 4));
        self.append_to_active_container(el);
        self.mark_created(id.clone());
        Ok(Value::Elements {
            ids: vec![id],
            explicit_id: false,
        })
    }

    fn fn_poly(&mut self, args: &EvaluatedArgs, closed: bool) -> Result<Value, String> {
        let tag = if closed { "polygon" } else { "polyline" };
        let list_val = args
            .positional
            .first()
            .or_else(|| args.get_named(&["points"]))
            .ok_or_else(|| format!("{tag}() requires a list of (x, y) points"))?;
        let items = match list_val {
            Value::List(xs) => xs,
            other => {
                return Err(format!(
                    "{tag}() expects a list of points, got {}",
                    other.display_compact()
                ));
            }
        };
        let mut pts_str = Vec::with_capacity(items.len());
        for item in items {
            let (x, y) = as_point_pair(item, tag)?;
            pts_str.push(format!("{},{}", fmt_coord(x, 4), fmt_coord(y, 4)));
        }
        let id = self.session.document().next_unique_id(tag);
        let mut el = Element::new(tag);
        el.set_id(id.clone());
        el.set_attr("points", pts_str.join(" "));
        if !closed {
            el.set_attr("fill", "none");
        }
        self.append_to_active_container(el);
        self.mark_created(id.clone());
        Ok(Value::Elements {
            ids: vec![id],
            explicit_id: false,
        })
    }

    fn fn_star(&mut self, args: &EvaluatedArgs) -> Result<Value, String> {
        let at = args.named_point(&["at"], "star")?;
        let (cx, cy, r_outer, r_inner, pos_pts) = if at.is_some() || args.positional.len() == 2 {
            let (ax, ay) = at.unwrap_or((0.0, 0.0));
            let ro = args
                .positional
                .first()
                .map(|v| as_number(v, "star r_outer"))
                .transpose()?
                .or(args.named_num(&["r_outer"], "star")?)
                .ok_or_else(|| "star() requires r_outer".to_string())?;
            let ri = args
                .positional
                .get(1)
                .map(|v| as_number(v, "star r_inner"))
                .transpose()?
                .or(args.named_num(&["r_inner"], "star")?)
                .ok_or_else(|| "star() requires r_inner".to_string())?;
            (ax, ay, ro, ri, None)
        } else if args.positional.len() >= 4 {
            let cx = as_number(&args.positional[0], "star cx")?;
            let cy = as_number(&args.positional[1], "star cy")?;
            let ro = as_number(&args.positional[2], "star r_outer")?;
            let ri = as_number(&args.positional[3], "star r_inner")?;
            let pts = args
                .positional
                .get(4)
                .map(|v| as_number(v, "star points"))
                .transpose()?;
            (cx, cy, ro, ri, pts)
        } else {
            let cx = args.named_num(&["cx", "x"], "star")?.unwrap_or(0.0);
            let cy = args.named_num(&["cy", "y"], "star")?.unwrap_or(0.0);
            let ro = args
                .named_num(&["r_outer"], "star")?
                .ok_or_else(|| "star() requires r_outer".to_string())?;
            let ri = args
                .named_num(&["r_inner"], "star")?
                .ok_or_else(|| "star() requires r_inner".to_string())?;
            (cx, cy, ro, ri, None)
        };
        let points = args
            .named_num(&["points"], "star")?
            .or(pos_pts)
            .unwrap_or(5.0)
            .round()
            .max(2.0) as usize;

        let p = star_path(cx, cy, r_outer, r_inner, points);
        let id = self.session.document().next_unique_id("star");
        let mut el = Element::new("path");
        el.set_id(id.clone());
        el.set_attr("d", p.to_svg_d(4));
        self.append_to_active_container(el);
        self.mark_created(id.clone());
        Ok(Value::Elements {
            ids: vec![id],
            explicit_id: false,
        })
    }

    fn fn_regpoly(&mut self, args: &EvaluatedArgs) -> Result<Value, String> {
        let at = args.named_point(&["at"], "regpoly")?;
        let (cx, cy, r, pos_sides) = if at.is_some() || args.positional.len() == 1 {
            let (ax, ay) = at.unwrap_or((0.0, 0.0));
            let r = args
                .positional
                .first()
                .map(|v| as_number(v, "regpoly r"))
                .transpose()?
                .or(args.named_num(&["r", "radius"], "regpoly")?)
                .ok_or_else(|| "regpoly() requires r".to_string())?;
            (ax, ay, r, None)
        } else if args.positional.len() >= 3 {
            let cx = as_number(&args.positional[0], "regpoly cx")?;
            let cy = as_number(&args.positional[1], "regpoly cy")?;
            let r = as_number(&args.positional[2], "regpoly r")?;
            let sides = args
                .positional
                .get(3)
                .map(|v| as_number(v, "regpoly sides"))
                .transpose()?;
            (cx, cy, r, sides)
        } else {
            let cx = args.named_num(&["cx", "x"], "regpoly")?.unwrap_or(0.0);
            let cy = args.named_num(&["cy", "y"], "regpoly")?.unwrap_or(0.0);
            let r = args
                .named_num(&["r", "radius"], "regpoly")?
                .ok_or_else(|| "regpoly() requires r".to_string())?;
            (cx, cy, r, None)
        };
        let sides = args
            .named_num(&["sides"], "regpoly")?
            .or(pos_sides)
            .unwrap_or(6.0)
            .round()
            .max(3.0) as usize;

        let p = regular_polygon_path(cx, cy, r, sides);
        let id = self.session.document().next_unique_id("poly");
        let mut el = Element::new("path");
        el.set_id(id.clone());
        el.set_attr("d", p.to_svg_d(4));
        self.append_to_active_container(el);
        self.mark_created(id.clone());
        Ok(Value::Elements {
            ids: vec![id],
            explicit_id: false,
        })
    }

    fn fn_path(&mut self, args: &EvaluatedArgs) -> Result<Value, String> {
        let d = if let Some(v) = args.positional.first() {
            as_string(v, "path d")?
        } else if let Some(s) = args.named_str(&["d"], "path")? {
            s
        } else {
            return Err("path() requires an SVG path string".to_string());
        };
        // Validate path syntax deterministically.
        Path::parse_svg(&d).map_err(|e| format!("invalid path data: {e}"))?;

        let id = self.session.document().next_unique_id("path");
        let mut el = Element::new("path");
        el.set_id(id.clone());
        el.set_attr("d", d);
        self.append_to_active_container(el);
        self.mark_created(id.clone());
        Ok(Value::Elements {
            ids: vec![id],
            explicit_id: false,
        })
    }

    fn fn_text(&mut self, args: &EvaluatedArgs) -> Result<Value, String> {
        let content = if let Some(v) = args.positional.first() {
            as_string(v, "text content")?
        } else if let Some(s) = args.named_str(&["text", "content"], "text")? {
            s
        } else {
            return Err("text() requires a text string".to_string());
        };

        let at = args.named_point(&["at"], "text")?;
        let x = args
            .named_num(&["x"], "text")?
            .or(at.map(|p| p.0))
            .or_else(|| args.positional.get(1).and_then(|v| as_number(v, "x").ok()))
            .unwrap_or(0.0);
        let y = args
            .named_num(&["y"], "text")?
            .or(at.map(|p| p.1))
            .or_else(|| args.positional.get(2).and_then(|v| as_number(v, "y").ok()))
            .unwrap_or(0.0);
        let size = args
            .named_num(&["size", "font_size"], "text")?
            .unwrap_or(24.0);
        let anchor = args.named_str(&["anchor", "text_anchor"], "text")?;
        let bold = args.named_bool(&["bold"], "text")?.unwrap_or(false);
        let italic = args.named_bool(&["italic"], "text")?.unwrap_or(false);
        let letter_spacing = args.named_num(&["letter_spacing"], "text")?;
        let font = args.named_str(&["font", "font_family"], "text")?;

        let id = self.session.document().next_unique_id("text");
        let mut el = Element::new("text");
        el.set_id(id.clone());
        el.set_attr("x", fmt_coord(x, 4));
        el.set_attr("y", fmt_coord(y, 4));
        el.set_attr("font-size", fmt_coord(size, 4));
        if let Some(a) = anchor {
            let norm = a.trim().to_ascii_lowercase();
            if matches!(norm.as_str(), "start" | "middle" | "end") {
                el.set_attr("text-anchor", norm);
            } else {
                return Err(format!(
                    "text() invalid anchor '{a}' (expected start, middle, or end)"
                ));
            }
        }
        if bold {
            el.set_attr("font-weight", "bold");
        }
        if italic {
            el.set_attr("font-style", "italic");
        }
        if let Some(ls) = letter_spacing {
            el.set_attr("letter-spacing", fmt_coord(ls, 4));
        }
        if let Some(f) = font {
            el.set_attr("font-family", normalize_font_family(&f));
        }
        append_rich_text_children(&mut el, &content, size);

        self.append_to_active_container(el);
        self.mark_created(id.clone());
        Ok(Value::Elements {
            ids: vec![id],
            explicit_id: false,
        })
    }

    fn fn_select(&mut self, args: &EvaluatedArgs) -> Result<Value, String> {
        let sel = args
            .positional
            .first()
            .ok_or_else(|| "select() requires a selector string".to_string())?;
        let query = as_string(sel, "select")?;
        let mut ids = Vec::new();
        let mut seen = HashSet::new();
        for part in query.split(',') {
            let trimmed = part.trim();
            if trimmed.is_empty() {
                continue;
            }
            let matched = if let Some(id) = trimmed.strip_prefix('#') {
                if self.session.document().find_by_id(id).is_some() {
                    vec![id.to_string()]
                } else {
                    return Err(format!("select(): element '#{id}' not found"));
                }
            } else if let Some(cls) = trimmed.strip_prefix('.') {
                self.session.document().ids_by_class(cls)
            } else {
                self.session.document().ids_by_tag(trimmed)
            };
            for id in matched {
                if seen.insert(id.clone()) {
                    ids.push(id);
                }
            }
        }
        Ok(Value::Elements {
            ids,
            explicit_id: true,
        })
    }

    fn fn_delete(&mut self, args: &EvaluatedArgs) -> Result<Value, String> {
        let target = args
            .positional
            .first()
            .ok_or_else(|| "delete() requires a selector or element handle".to_string())?;
        let ids = self.resolve_selector_or_elements(target, "delete")?;
        for id in &ids {
            if self.session.document_mut().remove_by_id(id) {
                self.mark_deleted(id);
            }
        }
        Ok(Value::Unit)
    }

    fn fn_duplicate(&mut self, args: &EvaluatedArgs) -> Result<Value, String> {
        let target = args
            .positional
            .first()
            .ok_or_else(|| "duplicate() requires a selector or element handle".to_string())?;
        let ids = self.resolve_selector_or_elements(target, "duplicate")?;
        if ids.is_empty() {
            return Err("duplicate(): no matching elements found".to_string());
        }
        let alias = args.named_str(&["as", "id"], "duplicate")?;
        if alias.is_some() && ids.len() > 1 {
            return Err("duplicate(..., as=...) only applies to a single element".to_string());
        }

        let mut new_ids = Vec::with_capacity(ids.len());
        for id in &ids {
            let nid = duplicate_element_by_id(self.session.document_mut(), id, alias.as_deref())?;
            self.mark_created(nid.clone());
            new_ids.push(nid);
        }
        Ok(Value::Elements {
            ids: new_ids,
            explicit_id: alias.is_some(),
        })
    }

    fn fn_bbox(&self, args: &EvaluatedArgs) -> Result<Value, String> {
        let target = args
            .positional
            .first()
            .ok_or_else(|| "bbox() requires an element id or handle".to_string())?;
        let rect = self.resolve_target_rect(target, "bbox")?;
        Ok(Value::BBox(rect))
    }

    fn fn_inside(&self, args: &EvaluatedArgs) -> Result<Value, String> {
        if args.positional.len() != 2 {
            return Err("inside() expects (element, container)".to_string());
        }
        let inner = self.resolve_target_rect(&args.positional[0], "inside")?;
        let outer = self.resolve_target_rect(&args.positional[1], "inside")?;
        Ok(Value::Bool(rect_inside(inner, outer)))
    }

    fn fn_overlaps(&self, args: &EvaluatedArgs, negate: bool) -> Result<Value, String> {
        let name = if negate { "no_overlap" } else { "overlaps" };
        if args.positional.len() != 2 {
            return Err(format!("{name}() expects 2 element arguments"));
        }
        let a = self.resolve_target_rect(&args.positional[0], name)?;
        let b = self.resolve_target_rect(&args.positional[1], name)?;
        let ov = rects_overlap(a, b);
        Ok(Value::Bool(if negate { !ov } else { ov }))
    }

    fn fn_contrast(&self, args: &EvaluatedArgs) -> Result<Value, String> {
        if args.positional.len() != 2 {
            return Err("contrast() expects (fg_color, bg_color)".to_string());
        }
        let fg_raw = as_string(&args.positional[0], "contrast fg")?;
        let bg_raw = as_string(&args.positional[1], "contrast bg")?;
        let fg_str = self.resolve_swatch(&fg_raw)?;
        let bg_str = self.resolve_swatch(&bg_raw)?;
        let fg = Color::parse(&fg_str)
            .ok_or_else(|| format!("contrast(): invalid foreground color '{fg_str}'"))?;
        let bg = Color::parse(&bg_str)
            .ok_or_else(|| format!("contrast(): invalid background color '{bg_str}'"))?;
        let eff_bg = if bg.a < 255 {
            Color::blend_over(bg, Color::WHITE)
        } else {
            bg
        };
        let eff_fg = if fg.a < 255 {
            Color::blend_over(fg, eff_bg)
        } else {
            fg
        };
        Ok(Value::Number(Color::contrast_ratio(eff_fg, eff_bg)))
    }

    // =========================================================================
    // Pipe operators
    // =========================================================================

    fn eval_pipe(
        &mut self,
        target: Value,
        op_name: &str,
        raw_args: &[CallArg],
        span: Span,
    ) -> Result<Value, String> {
        let (mut ids, mut explicit_id) = match target {
            Value::Elements { ids, explicit_id } => (ids, explicit_id),
            other => {
                return Err(format!(
                    "pipe operator '{op_name}' requires element handle on LHS at {}:{}, got {}",
                    span.line,
                    span.col,
                    other.display_compact()
                ));
            }
        };

        // Handle boolean ops first so we can inspect whether the tool argument was created inline.
        if matches!(op_name, "union" | "diff" | "intersect" | "xor") {
            let op = match op_name {
                "union" => BoolOp::Union,
                "diff" => BoolOp::Difference,
                "intersect" => BoolOp::Intersection,
                "xor" => BoolOp::Exclusion,
                _ => unreachable!(),
            };
            self.pipe_boolean(&ids, op, op_name, raw_args)?;
            return Ok(Value::Elements { ids, explicit_id });
        }

        if op_name == "clip" {
            self.pipe_clip(&ids, raw_args)?;
            return Ok(Value::Elements { ids, explicit_id });
        }

        let args = self.eval_args(raw_args)?;

        match op_name {
            // ---- Styling ----
            "id" => {
                let new_id = args
                    .positional
                    .first()
                    .map(|v| as_string(v, "id"))
                    .transpose()?
                    .ok_or_else(|| "id() requires a string argument".to_string())?;
                let clean = new_id
                    .trim()
                    .strip_prefix('#')
                    .unwrap_or(new_id.trim())
                    .to_string();
                if ids.len() != 1 {
                    return Err(format!(
                        "id() requires exactly 1 element, got {}",
                        ids.len()
                    ));
                }
                let old_id = ids[0].clone();
                if old_id != clean {
                    if self.session.document().find_by_id(&clean).is_some() {
                        return Err(format!("id(): element id '{clean}' already exists"));
                    }
                    if let Some(el) = self.session.document_mut().find_by_id_mut(&old_id) {
                        el.set_id(clean.clone());
                    }
                    self.rename_tracked_id(&old_id, &clean);
                    ids[0] = clean;
                }
                explicit_id = true;
            }
            "class" => {
                let cls = args
                    .positional
                    .first()
                    .map(|v| as_string(v, "class"))
                    .transpose()?
                    .ok_or_else(|| "class() requires a string argument".to_string())?;
                for id in &ids {
                    if let Some(el) = self.session.document_mut().find_by_id_mut(id) {
                        el.set_attr("class", cls.clone());
                    }
                    self.mark_modified(id);
                }
            }
            "fill" => {
                let raw = args
                    .positional
                    .first()
                    .map(|v| as_string(v, "fill"))
                    .transpose()?
                    .or(args.named_str(&["color", "paint"], "fill")?)
                    .ok_or_else(|| "fill() requires a paint/color argument".to_string())?;
                let paint = self.resolve_swatch(&raw)?;
                let fill_op = args.named_num(&["opacity"], "fill")?;
                let fill_rule = args.named_str(&["rule", "fill_rule"], "fill")?;
                for id in &ids {
                    if let Some(el) = self.session.document_mut().find_by_id_mut(id) {
                        el.set_style_prop("fill", &paint);
                        if let Some(op) = fill_op {
                            el.set_style_prop("fill-opacity", &fmt_coord(op.clamp(0.0, 1.0), 4));
                        }
                        if let Some(ref rule) = fill_rule {
                            el.set_style_prop("fill-rule", rule);
                        }
                    }
                    self.mark_modified(id);
                }
            }
            "stroke" => {
                let raw = args
                    .positional
                    .first()
                    .map(|v| as_string(v, "stroke"))
                    .transpose()?
                    .or(args.named_str(&["color", "paint"], "stroke")?)
                    .ok_or_else(|| "stroke() requires a paint/color argument".to_string())?;
                let paint = self.resolve_swatch(&raw)?;
                let width = args.named_num(&["width", "w"], "stroke")?.or_else(|| {
                    args.positional
                        .get(1)
                        .and_then(|v| as_number(v, "width").ok())
                });
                let cap = args.named_str(&["cap", "linecap"], "stroke")?;
                let join = args.named_str(&["join", "linejoin"], "stroke")?;
                let op = args.named_num(&["opacity"], "stroke")?;
                let miter = args.named_num(&["miterlimit"], "stroke")?;
                let dash = match args.get_named(&["dash", "dasharray"]) {
                    Some(Value::List(xs)) => {
                        let mut nums = Vec::with_capacity(xs.len());
                        for item in xs {
                            nums.push(fmt_coord(as_number(item, "stroke dash")?, 4));
                        }
                        Some(nums.join(","))
                    }
                    Some(Value::Str(s)) => Some(s.clone()),
                    Some(other) => {
                        return Err(format!(
                            "stroke dash expects list or string, got {}",
                            other.display_compact()
                        ));
                    }
                    None => None,
                };

                for id in &ids {
                    if let Some(el) = self.session.document_mut().find_by_id_mut(id) {
                        el.set_style_prop("stroke", &paint);
                        if let Some(w) = width {
                            el.set_style_prop("stroke-width", &fmt_coord(w, 4));
                        }
                        if let Some(ref c) = cap {
                            el.set_style_prop("stroke-linecap", c);
                        }
                        if let Some(ref j) = join {
                            el.set_style_prop("stroke-linejoin", j);
                        }
                        if let Some(ref d) = dash {
                            el.set_style_prop("stroke-dasharray", d);
                        }
                        if let Some(o) = op {
                            el.set_style_prop("stroke-opacity", &fmt_coord(o.clamp(0.0, 1.0), 4));
                        }
                        if let Some(m) = miter {
                            el.set_style_prop("stroke-miterlimit", &fmt_coord(m, 4));
                        }
                    }
                    self.mark_modified(id);
                }
            }
            "opacity" => {
                let op = args
                    .positional
                    .first()
                    .map(|v| as_number(v, "opacity"))
                    .transpose()?
                    .ok_or_else(|| "opacity() requires a number".to_string())?
                    .clamp(0.0, 1.0);
                let val_str = fmt_coord(op, 4);
                for id in &ids {
                    if let Some(el) = self.session.document_mut().find_by_id_mut(id) {
                        el.set_style_prop("opacity", &val_str);
                    }
                    self.mark_modified(id);
                }
            }
            "set" => {
                if args.named.is_empty() && args.positional.len() == 2 {
                    let k = as_string(&args.positional[0], "set attr")?;
                    let v = self.value_to_attr_string(&args.positional[1])?;
                    for id in &ids {
                        if let Some(el) = self.session.document_mut().find_by_id_mut(id) {
                            el.set_attr(k.clone(), v.clone());
                        }
                        self.mark_modified(id);
                    }
                } else {
                    // Deterministic attribute order
                    let mut pairs: Vec<(String, String)> = Vec::with_capacity(args.named.len());
                    for (k, v) in &args.named {
                        pairs.push((k.clone(), self.value_to_attr_string(v)?));
                    }
                    pairs.sort_by(|a, b| a.0.cmp(&b.0));
                    for id in &ids {
                        if let Some(el) = self.session.document_mut().find_by_id_mut(id) {
                            for (k, v) in &pairs {
                                el.set_attr(k.clone(), v.clone());
                            }
                        }
                        self.mark_modified(id);
                    }
                }
            }

            // ---- Transforms & Alignment ----
            "translate" => {
                let dx = args
                    .positional
                    .first()
                    .map(|v| as_number(v, "translate dx"))
                    .transpose()?
                    .or(args.named_num(&["dx", "x"], "translate")?)
                    .unwrap_or(0.0);
                let dy = args
                    .positional
                    .get(1)
                    .map(|v| as_number(v, "translate dy"))
                    .transpose()?
                    .or(args.named_num(&["dy", "y"], "translate")?)
                    .unwrap_or(0.0);
                let op = Transform::translate(dx, dy);
                for id in &ids {
                    apply_world_transform(self.session.document_mut(), id, op)?;
                    self.mark_modified(id);
                }
            }
            "scale" => {
                let sx = args
                    .positional
                    .first()
                    .map(|v| as_number(v, "scale sx"))
                    .transpose()?
                    .or(args.named_num(&["sx", "x"], "scale")?)
                    .ok_or_else(|| "scale() requires sx".to_string())?;
                let sy = args
                    .positional
                    .get(1)
                    .map(|v| as_number(v, "scale sy"))
                    .transpose()?
                    .or(args.named_num(&["sy", "y"], "scale")?)
                    .unwrap_or(sx);
                for id in &ids {
                    let c = element_visual_bbox(self.session.document(), id)
                        .map(|r| r.center())
                        .unwrap_or(Point::ZERO);
                    let op = Transform::translate(c.x, c.y)
                        .concat(Transform::scale(sx, sy))
                        .concat(Transform::translate(-c.x, -c.y));
                    apply_world_transform(self.session.document_mut(), id, op)?;
                    self.mark_modified(id);
                }
            }
            "rotate" => {
                let deg = args
                    .positional
                    .first()
                    .map(|v| as_number(v, "rotate deg"))
                    .transpose()?
                    .or(args.named_num(&["deg", "angle"], "rotate")?)
                    .ok_or_else(|| "rotate() requires angle in degrees".to_string())?;
                let explicit_pivot = if args.positional.len() >= 3 {
                    Some((
                        as_number(&args.positional[1], "rotate cx")?,
                        as_number(&args.positional[2], "rotate cy")?,
                    ))
                } else if let (Some(cx), Some(cy)) = (
                    args.named_num(&["cx"], "rotate")?,
                    args.named_num(&["cy"], "rotate")?,
                ) {
                    Some((cx, cy))
                } else {
                    args.named_point(&["at", "pivot"], "rotate")?
                };
                for id in &ids {
                    let (cx, cy) = explicit_pivot.unwrap_or_else(|| {
                        element_visual_bbox(self.session.document(), id)
                            .map(|r| {
                                let c = r.center();
                                (c.x, c.y)
                            })
                            .unwrap_or((0.0, 0.0))
                    });
                    let op = Transform::rotate_around_deg(deg, cx, cy);
                    apply_world_transform(self.session.document_mut(), id, op)?;
                    self.mark_modified(id);
                }
            }
            "flip_x" => {
                for id in &ids {
                    let cx = element_visual_bbox(self.session.document(), id)
                        .map(|r| r.center().x)
                        .unwrap_or(0.0);
                    let op = Transform::translate(cx, 0.0)
                        .concat(Transform::scale(-1.0, 1.0))
                        .concat(Transform::translate(-cx, 0.0));
                    apply_world_transform(self.session.document_mut(), id, op)?;
                    self.mark_modified(id);
                }
            }
            "flip_y" => {
                for id in &ids {
                    let cy = element_visual_bbox(self.session.document(), id)
                        .map(|r| r.center().y)
                        .unwrap_or(0.0);
                    let op = Transform::translate(0.0, cy)
                        .concat(Transform::scale(1.0, -1.0))
                        .concat(Transform::translate(0.0, -cy));
                    apply_world_transform(self.session.document_mut(), id, op)?;
                    self.mark_modified(id);
                }
            }
            "align" => {
                let target_val = args
                    .positional
                    .first()
                    .or_else(|| args.get_named(&["target", "to"]))
                    .ok_or_else(|| "align() requires a target (canvas or '#id')".to_string())?;
                let target_rect = self.resolve_target_rect(target_val, "align")?;
                let pad = args.named_num(&["pad", "padding"], "align")?.unwrap_or(0.0);
                let h_opt = args.named_str(&["h", "horizontal"], "align")?;
                let v_opt = args.named_str(&["v", "vertical"], "align")?;
                let (h_mode, v_mode) = match (h_opt, v_opt) {
                    (None, None) => (Some("center".to_string()), Some("center".to_string())),
                    (h, v) => (h, v),
                };

                for id in &ids {
                    let Some(bb) = element_visual_bbox(self.session.document(), id) else {
                        continue;
                    };
                    let mut dx = 0.0;
                    let mut dy = 0.0;
                    if let Some(ref h) = h_mode {
                        match h.trim().to_ascii_lowercase().as_str() {
                            "left" => dx = (target_rect.min_x + pad) - bb.min_x,
                            "right" => dx = (target_rect.max_x - pad) - bb.max_x,
                            "center" | "hcenter" | "middle" => {
                                dx = target_rect.center().x - bb.center().x
                            }
                            "none" => {}
                            other => {
                                return Err(format!("align(): unknown h='{other}'"));
                            }
                        }
                    }
                    if let Some(ref v) = v_mode {
                        match v.trim().to_ascii_lowercase().as_str() {
                            "top" => dy = (target_rect.min_y + pad) - bb.min_y,
                            "bottom" => dy = (target_rect.max_y - pad) - bb.max_y,
                            "center" | "vcenter" | "middle" => {
                                dy = target_rect.center().y - bb.center().y
                            }
                            "none" => {}
                            other => {
                                return Err(format!("align(): unknown v='{other}'"));
                            }
                        }
                    }
                    if dx.abs() > 1e-12 || dy.abs() > 1e-12 {
                        apply_world_transform(
                            self.session.document_mut(),
                            id,
                            Transform::translate(dx, dy),
                        )?;
                        self.mark_modified(id);
                    }
                }
            }

            // ---- Filters ----
            "blur" => {
                let sx = args
                    .positional
                    .first()
                    .map(|v| as_number(v, "blur sigma"))
                    .transpose()?
                    .or(args.named_num(&["sigma", "std_dev"], "blur")?)
                    .ok_or_else(|| "blur() requires sigma".to_string())?;
                let sy = args
                    .positional
                    .get(1)
                    .map(|v| as_number(v, "blur sy"))
                    .transpose()?;
                let filter_id = self.session.document().next_unique_id("blur_");
                let mut filter = Element::new("filter");
                filter.set_id(filter_id.clone());
                let mut fe = Element::new("feGaussianBlur");
                let std_dev = match sy {
                    Some(y) => format!("{} {}", fmt_coord(sx, 4), fmt_coord(y, 4)),
                    None => fmt_coord(sx, 4),
                };
                fe.set_attr("stdDeviation", std_dev);
                filter.push_child(fe);
                self.session
                    .document_mut()
                    .ensure_defs_mut()
                    .push_child(filter);

                let filter_ref = format!("url(#{filter_id})");
                for id in &ids {
                    if let Some(el) = self.session.document_mut().find_by_id_mut(id) {
                        el.set_style_prop("filter", &filter_ref);
                    }
                    self.mark_modified(id);
                }
            }
            "shadow" => {
                let dx = args
                    .named_num(&["dx"], "shadow")?
                    .or_else(|| {
                        args.positional
                            .first()
                            .and_then(|v| as_number(v, "dx").ok())
                    })
                    .unwrap_or(4.0);
                let dy = args
                    .named_num(&["dy"], "shadow")?
                    .or_else(|| args.positional.get(1).and_then(|v| as_number(v, "dy").ok()))
                    .unwrap_or(4.0);
                let blur = args
                    .named_num(&["blur", "std_dev", "sigma"], "shadow")?
                    .or_else(|| {
                        args.positional
                            .get(2)
                            .and_then(|v| as_number(v, "blur").ok())
                    })
                    .unwrap_or(6.0);
                let color_raw = args
                    .named_str(&["color"], "shadow")?
                    .or_else(|| {
                        args.positional
                            .get(3)
                            .and_then(|v| as_string(v, "color").ok())
                    })
                    .unwrap_or_else(|| "#00000055".to_string());
                let color_str = self.resolve_swatch(&color_raw)?;
                let extra_op = args.named_num(&["opacity"], "shadow")?.unwrap_or(1.0);

                let (flood_color, flood_opacity) = if let Some(c) = Color::parse(&color_str) {
                    (
                        Color::rgb(c.r, c.g, c.b).to_hex(),
                        ((c.a as f64) / 255.0 * extra_op).clamp(0.0, 1.0),
                    )
                } else {
                    (color_str, extra_op.clamp(0.0, 1.0))
                };

                let filter_id = self.session.document().next_unique_id("shadow_");
                let mut filter = Element::new("filter");
                filter.set_id(filter_id.clone());
                let mut fe = Element::new("feDropShadow");
                fe.set_attr("dx", fmt_coord(dx, 4));
                fe.set_attr("dy", fmt_coord(dy, 4));
                fe.set_attr("stdDeviation", fmt_coord(blur, 4));
                fe.set_attr("flood-color", flood_color);
                fe.set_attr("flood-opacity", fmt_coord(flood_opacity, 4));
                filter.push_child(fe);
                self.session
                    .document_mut()
                    .ensure_defs_mut()
                    .push_child(filter);

                let filter_ref = format!("url(#{filter_id})");
                for id in &ids {
                    if let Some(el) = self.session.document_mut().find_by_id_mut(id) {
                        el.set_style_prop("filter", &filter_ref);
                    }
                    self.mark_modified(id);
                }
            }

            // ---- Path Conversion & LPEs ----
            "to_path" => {
                for id in &ids {
                    convert_element_to_path_in_place(self.session.document_mut(), id)?;
                    self.mark_modified(id);
                }
            }
            "fillet" => {
                let radius = args
                    .positional
                    .first()
                    .map(|v| as_number(v, "fillet radius"))
                    .transpose()?
                    .or(args.named_num(&["radius", "r"], "fillet")?)
                    .ok_or_else(|| "fillet() requires radius".to_string())?;
                for id in &ids {
                    let (p, _) = element_local_path(self.session.document(), id)?;
                    let out = fillet_corners(&p, radius);
                    if let Some(el) = self.session.document_mut().find_by_id_mut(id) {
                        rewrite_element_as_path(el, &out, true);
                    }
                    self.mark_modified(id);
                }
            }
            "chamfer" => {
                let dist = args
                    .positional
                    .first()
                    .map(|v| as_number(v, "chamfer dist"))
                    .transpose()?
                    .or(args.named_num(&["dist", "distance", "d"], "chamfer")?)
                    .ok_or_else(|| "chamfer() requires distance".to_string())?;
                for id in &ids {
                    let (p, _) = element_local_path(self.session.document(), id)?;
                    let out = chamfer_corners(&p, dist);
                    if let Some(el) = self.session.document_mut().find_by_id_mut(id) {
                        rewrite_element_as_path(el, &out, true);
                    }
                    self.mark_modified(id);
                }
            }
            "offset" => {
                let delta = args
                    .positional
                    .first()
                    .map(|v| as_number(v, "offset delta"))
                    .transpose()?
                    .or(args.named_num(&["delta", "d"], "offset")?)
                    .ok_or_else(|| "offset() requires delta".to_string())?;
                let join_override = args.named_str(&["join"], "offset")?;
                for id in &ids {
                    let (p, ctx) = element_local_path(self.session.document(), id)?;
                    let join = match join_override
                        .as_deref()
                        .map(str::to_ascii_lowercase)
                        .as_deref()
                    {
                        Some("round") => LineJoin::Round,
                        Some("bevel") => LineJoin::Bevel,
                        Some("miter") => LineJoin::Miter,
                        None => ctx.resolved_style.stroke_linejoin,
                        Some(other) => {
                            return Err(format!("offset(): unknown join '{other}'"));
                        }
                    };
                    let out = offset_path(
                        &p,
                        delta,
                        join,
                        ctx.resolved_style.stroke_miterlimit,
                        GEOM_TOL,
                    );
                    if let Some(el) = self.session.document_mut().find_by_id_mut(id) {
                        rewrite_element_as_path(el, &out, true);
                    }
                    self.mark_modified(id);
                }
            }
            "simplify" => {
                let tol = args
                    .positional
                    .first()
                    .map(|v| as_number(v, "simplify tol"))
                    .transpose()?
                    .or(args.named_num(&["tol", "tolerance"], "simplify")?)
                    .unwrap_or(1.0);
                for id in &ids {
                    let (p, _) = element_local_path(self.session.document(), id)?;
                    let out = simplify_path(&p, tol);
                    if let Some(el) = self.session.document_mut().find_by_id_mut(id) {
                        rewrite_element_as_path(el, &out, true);
                    }
                    self.mark_modified(id);
                }
            }
            "mirror" => {
                let axis = args
                    .named_str(&["axis"], "mirror")?
                    .or_else(|| {
                        args.positional
                            .first()
                            .and_then(|v| as_string(v, "axis").ok())
                    })
                    .unwrap_or_else(|| "x".to_string())
                    .trim()
                    .to_ascii_lowercase();
                let fuse = args.named_bool(&["fuse"], "mirror")?.unwrap_or(true);
                let axis_at = args.named_num(&["at"], "mirror")?;
                if !matches!(axis.as_str(), "x" | "y" | "vertical" | "horizontal") {
                    return Err(format!("mirror(): axis must be 'x' or 'y', got '{axis}'"));
                }
                for id in &ids {
                    let (p, _) = element_local_path(self.session.document(), id)?;
                    let bb = p.bbox();
                    let (p1, p2) = match axis.as_str() {
                        "x" | "vertical" => {
                            let x = axis_at.unwrap_or(bb.max_x);
                            (Point::new(x, bb.min_y), Point::new(x, bb.max_y + 1.0))
                        }
                        _ => {
                            let y = axis_at.unwrap_or(bb.max_y);
                            (Point::new(bb.min_x, y), Point::new(bb.max_x + 1.0, y))
                        }
                    };
                    let out = mirror_symmetry(&p, p1, p2, fuse);
                    if let Some(el) = self.session.document_mut().find_by_id_mut(id) {
                        rewrite_element_as_path(el, &out, true);
                    }
                    self.mark_modified(id);
                }
            }
            "stroke_to_path" => {
                for id in &ids {
                    let (p, ctx) = element_local_path(self.session.document(), id)?;
                    let st = &ctx.resolved_style;
                    let dash = if st.stroke_dasharray.is_empty() {
                        None
                    } else {
                        Some(st.stroke_dasharray.as_slice())
                    };
                    let expanded = geom_stroke_to_path(
                        &p,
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
                    if let Some(el) = self.session.document_mut().find_by_id_mut(id) {
                        rewrite_element_as_path(el, &expanded, true);
                        if let Some(fv) = new_fill {
                            el.set_style_prop("fill", &fv);
                        }
                        el.set_style_prop("stroke", "none");
                        el.remove_attr("stroke-width");
                        el.remove_attr("stroke-dasharray");
                        el.remove_attr("stroke-dashoffset");
                        el.remove_attr("stroke-linecap");
                        el.remove_attr("stroke-linejoin");
                    }
                    self.mark_modified(id);
                }
            }
            "powerstroke" => {
                let list_val = args
                    .positional
                    .first()
                    .or_else(|| args.get_named(&["widths", "points"]))
                    .ok_or_else(|| "powerstroke() requires [(t, width), ...]".to_string())?;
                let items = match list_val {
                    Value::List(xs) => xs,
                    other => {
                        return Err(format!(
                            "powerstroke() expects list of (t, width) tuples, got {}",
                            other.display_compact()
                        ));
                    }
                };
                let mut widths = Vec::with_capacity(items.len());
                for item in items {
                    widths.push(as_point_pair(item, "powerstroke")?);
                }
                for id in &ids {
                    let (p, ctx) = element_local_path(self.session.document(), id)?;
                    let expanded = powerstroke(&p, &widths, GEOM_TOL);
                    let move_stroke = matches!(ctx.resolved_style.fill, Paint::None)
                        && !matches!(ctx.resolved_style.stroke, Paint::None);
                    let stroke_paint = ctx.resolved_style.stroke.to_svg_string();
                    if let Some(el) = self.session.document_mut().find_by_id_mut(id) {
                        rewrite_element_as_path(el, &expanded, true);
                        if move_stroke {
                            el.set_style_prop("fill", &stroke_paint);
                            el.set_style_prop("stroke", "none");
                        }
                    }
                    self.mark_modified(id);
                }
            }

            "repeat_radial" => {
                let count_f = args
                    .positional
                    .first()
                    .map(|v| as_number(v, "repeat_radial count"))
                    .transpose()?
                    .or(args.named_num(&["count", "n"], "repeat_radial")?)
                    .ok_or_else(|| {
                        "repeat_radial() requires count, cx, cy (and optional step)".to_string()
                    })?;
                let count = count_f.round() as usize;
                if count == 0 {
                    return Err("repeat_radial() count must be >= 1".to_string());
                }
                let cx = args
                    .positional
                    .get(1)
                    .map(|v| as_number(v, "repeat_radial cx"))
                    .transpose()?
                    .or(args.named_num(&["cx"], "repeat_radial")?)
                    .unwrap_or(self.session.document().width() * 0.5);
                let cy = args
                    .positional
                    .get(2)
                    .map(|v| as_number(v, "repeat_radial cy"))
                    .transpose()?
                    .or(args.named_num(&["cy"], "repeat_radial")?)
                    .unwrap_or(self.session.document().height() * 0.5);
                let step = args
                    .positional
                    .get(3)
                    .map(|v| as_number(v, "repeat_radial step"))
                    .transpose()?
                    .or(args.named_num(&["step", "angle"], "repeat_radial")?)
                    .unwrap_or(360.0 / (count as f64));
                let orig_ids = ids.clone();
                for i in 1..count {
                    let angle = step * (i as f64);
                    let tf = Transform::rotate_around_deg(angle, cx, cy);
                    for oid in &orig_ids {
                        let new_id =
                            duplicate_element_by_id(self.session.document_mut(), oid, None)?;
                        apply_world_transform(self.session.document_mut(), &new_id, tf)?;
                        self.mark_created(new_id.clone());
                        ids.push(new_id);
                    }
                }
            }
            "repeat_linear" => {
                let count_f = args
                    .positional
                    .first()
                    .map(|v| as_number(v, "repeat_linear count"))
                    .transpose()?
                    .or(args.named_num(&["count", "n"], "repeat_linear")?)
                    .ok_or_else(|| "repeat_linear() requires count, dx, dy".to_string())?;
                let count = count_f.round() as usize;
                if count == 0 {
                    return Err("repeat_linear() count must be >= 1".to_string());
                }
                let dx = args
                    .positional
                    .get(1)
                    .map(|v| as_number(v, "repeat_linear dx"))
                    .transpose()?
                    .or(args.named_num(&["dx"], "repeat_linear")?)
                    .unwrap_or(0.0);
                let dy = args
                    .positional
                    .get(2)
                    .map(|v| as_number(v, "repeat_linear dy"))
                    .transpose()?
                    .or(args.named_num(&["dy"], "repeat_linear")?)
                    .unwrap_or(0.0);
                let orig_ids = ids.clone();
                for i in 1..count {
                    let tf = Transform::translate(dx * (i as f64), dy * (i as f64));
                    for oid in &orig_ids {
                        let new_id =
                            duplicate_element_by_id(self.session.document_mut(), oid, None)?;
                        apply_world_transform(self.session.document_mut(), &new_id, tf)?;
                        self.mark_created(new_id.clone());
                        ids.push(new_id);
                    }
                }
            }

            other => {
                return Err(format!(
                    "unknown pipe operator '{other}' at {}:{}",
                    span.line, span.col
                ));
            }
        }

        Ok(Value::Elements { ids, explicit_id })
    }

    fn pipe_clip(&mut self, lhs_ids: &[String], raw_args: &[CallArg]) -> Result<(), String> {
        if raw_args.len() != 1 {
            return Err("clip() expects exactly 1 shape or selector argument".to_string());
        }
        let arg_expr = &raw_args[0].value;
        let pre_created_len = self.report.created_ids.len();
        let clip_val = self.eval_expr(arg_expr)?;
        let clip_ids = self.resolve_selector_or_elements(&clip_val, "clip")?;
        if clip_ids.is_empty() {
            return Err("clip(): clip shape resolved to no elements".to_string());
        }
        let inline_temp_ids: Vec<String> = if is_inline_shape_expr(arg_expr) {
            self.report.created_ids[pre_created_len..].to_vec()
        } else {
            Vec::new()
        };

        let mut combined = Path::new();
        for cid in &clip_ids {
            let (wp, _) = element_world_path(self.session.document(), cid)?;
            combined.append(&wp);
        }

        let clip_def_id = self.session.document().next_unique_id("__clip");
        let mut clip_el = Element::new("clipPath");
        clip_el.set_id(clip_def_id.clone());
        let mut path_el = Element::new("path");
        path_el.set_attr("d", combined.to_svg_d(4));
        clip_el.push_child(path_el);
        upsert_def_element(self.session.document_mut(), &clip_def_id, clip_el);

        let url = format!("url(#{clip_def_id})");
        for id in lhs_ids {
            if let Some(el) = self.session.document_mut().find_by_id_mut(id) {
                el.set_attr("clip-path", url.clone());
            }
            self.mark_modified(id);
        }

        for temp_id in &inline_temp_ids {
            if !lhs_ids.contains(temp_id) {
                self.session.document_mut().remove_by_id(temp_id);
                self.report.created_ids.retain(|c| c != temp_id);
                self.stmt_created.remove(temp_id);
            }
        }
        Ok(())
    }

    fn pipe_boolean(
        &mut self,
        lhs_ids: &[String],
        op: BoolOp,
        op_name: &str,
        raw_args: &[CallArg],
    ) -> Result<(), String> {
        if raw_args.len() != 1 {
            return Err(format!("{op_name}() expects exactly 1 tool shape argument"));
        }
        let arg_expr = &raw_args[0].value;
        let pre_created_len = self.report.created_ids.len();
        let tool_val = self.eval_expr(arg_expr)?;

        let tool_ids = self.resolve_selector_or_elements(&tool_val, op_name)?;
        if tool_ids.is_empty() {
            return Err(format!("{op_name}(): tool shape resolved to no elements"));
        }

        // Inline tool shapes created during evaluation of this argument should be cleaned up.
        let inline_temp_ids: Vec<String> = if is_inline_shape_expr(arg_expr) {
            self.report.created_ids[pre_created_len..].to_vec()
        } else {
            Vec::new()
        };

        // Combine all tool paths in world space
        let mut tool_path = Path::new();
        for tid in &tool_ids {
            let (tp, _) = element_world_path(self.session.document(), tid)?;
            tool_path.append(&tp);
        }

        for id in lhs_ids {
            let (base_world, base_ctx) = element_world_path(self.session.document(), id)?;
            let result = boolean_op(&base_world, &tool_path, op, GEOM_TOL);
            set_element_world_path(
                self.session.document_mut(),
                id,
                &result,
                base_ctx.parent_transform,
            )?;
            self.mark_modified(id);
        }

        // Remove inline temporary tool shapes from DOM & created_ids.
        for temp_id in &inline_temp_ids {
            if !lhs_ids.contains(temp_id) {
                self.session.document_mut().remove_by_id(temp_id);
                self.report.created_ids.retain(|c| c != temp_id);
                self.stmt_created.remove(temp_id);
            }
        }

        Ok(())
    }

    // =========================================================================
    // Target resolution helpers
    // =========================================================================

    fn resolve_selector_or_elements(&self, val: &Value, ctx: &str) -> Result<Vec<String>, String> {
        match val {
            Value::Elements { ids, .. } => Ok(ids.clone()),
            Value::Str(s) => {
                let t = s.trim();
                if let Some(id) = t.strip_prefix('#') {
                    if self.session.document().find_by_id(id).is_some() {
                        Ok(vec![id.to_string()])
                    } else {
                        Err(format!("{ctx}(): element '#{id}' not found"))
                    }
                } else if let Some(cls) = t.strip_prefix('.') {
                    Ok(self.session.document().ids_by_class(cls))
                } else if self.session.document().find_by_id(t).is_some() {
                    Ok(vec![t.to_string()])
                } else {
                    Ok(self.session.document().ids_by_tag(t))
                }
            }
            other => Err(format!(
                "{ctx}() expects selector string or element handle, got {}",
                other.display_compact()
            )),
        }
    }

    fn resolve_target_rect(&self, val: &Value, ctx: &str) -> Result<Rect, String> {
        match val {
            Value::Canvas => Ok(self.session.document().view_box()),
            Value::BBox(r) => Ok(*r),
            Value::Elements { ids, .. } => {
                let bb = selection_visual_bbox(self.session.document(), ids);
                if bb.is_empty() {
                    Err(format!(
                        "{ctx}(): element(s) [{}] have empty bbox",
                        ids.join(", ")
                    ))
                } else {
                    Ok(bb)
                }
            }
            Value::Str(s) => {
                let t = s.trim();
                if t.eq_ignore_ascii_case("canvas") {
                    return Ok(self.session.document().view_box());
                }
                let clean = t.strip_prefix('#').unwrap_or(t);
                element_visual_bbox(self.session.document(), clean).ok_or_else(|| {
                    format!("{ctx}(): element '#{clean}' not found or has empty bbox")
                })
            }
            other => Err(format!(
                "{ctx}() expects element id, handle, or canvas, got {}",
                other.display_compact()
            )),
        }
    }

    fn value_to_attr_string(&self, val: &Value) -> Result<String, String> {
        match val {
            Value::Str(s) => {
                if let Some(tok) = s.trim().strip_prefix('$') {
                    if let Some(sw) = self.swatches.get(tok) {
                        return Ok(sw.clone());
                    }
                }
                Ok(s.clone())
            }
            Value::Number(n) => Ok(fmt_coord(*n, 4)),
            Value::Bool(b) => Ok(b.to_string()),
            other => Ok(other.display_compact()),
        }
    }
}

fn is_inline_shape_expr(expr: &Expr) -> bool {
    match expr {
        Expr::Call { name, .. } => !matches!(name.as_str(), "select"),
        Expr::Pipe { lhs, .. } => is_inline_shape_expr(lhs),
        _ => false,
    }
}

fn upsert_def_element(doc: &mut inkless_svg::Document, id: &str, new_el: Element) {
    let defs = doc.ensure_defs_mut();
    if let Some(idx) = defs.children.iter().position(|n| match n {
        Node::Element(el) => el.id() == Some(id),
        Node::Text(_) => false,
    }) {
        defs.children[idx] = Node::Element(new_el);
    } else {
        defs.push_child(new_el);
    }
}

fn rect_inside(inner: Rect, outer: Rect) -> bool {
    !inner.is_empty()
        && !outer.is_empty()
        && inner.min_x >= outer.min_x - SPATIAL_EPS
        && inner.max_x <= outer.max_x + SPATIAL_EPS
        && inner.min_y >= outer.min_y - SPATIAL_EPS
        && inner.max_y <= outer.max_y + SPATIAL_EPS
}

fn rects_overlap(a: Rect, b: Rect) -> bool {
    if a.is_empty() || b.is_empty() {
        return false;
    }
    let ox = a.max_x.min(b.max_x) - a.min_x.max(b.min_x);
    let oy = a.max_y.min(b.max_y) - a.min_y.max(b.min_y);
    ox > SPATIAL_EPS && oy > SPATIAL_EPS
}

fn as_number(val: &Value, ctx: &str) -> Result<f64, String> {
    match val {
        Value::Number(n) if n.is_finite() => Ok(*n),
        other => Err(format!(
            "{ctx}: expected number, got {}",
            other.display_compact()
        )),
    }
}

fn as_bool(val: &Value, ctx: &str) -> Result<bool, String> {
    match val {
        Value::Bool(b) => Ok(*b),
        other => Err(format!(
            "{ctx}: expected boolean, got {}",
            other.display_compact()
        )),
    }
}

fn as_string(val: &Value, ctx: &str) -> Result<String, String> {
    match val {
        Value::Str(s) => Ok(s.clone()),
        other => Err(format!(
            "{ctx}: expected string, got {}",
            other.display_compact()
        )),
    }
}

fn as_point_pair(val: &Value, ctx: &str) -> Result<(f64, f64), String> {
    let items = match val {
        Value::Tuple(xs) | Value::List(xs) if xs.len() == 2 => xs,
        other => {
            return Err(format!(
                "{ctx}: expected (x, y) pair, got {}",
                other.display_compact()
            ));
        }
    };
    Ok((as_number(&items[0], ctx)?, as_number(&items[1], ctx)?))
}

fn eval_binary_values(op: BinOp, lv: &Value, rv: &Value, span: Span) -> Result<Value, String> {
    let loc = format!("'{}' at {}:{}", op.as_str(), span.line, span.col);
    match op {
        BinOp::Add => match (lv, rv) {
            (Value::Number(a), Value::Number(b)) => Ok(Value::Number(a + b)),
            (Value::Str(a), Value::Str(b)) => Ok(Value::Str(format!("{a}{b}"))),
            _ => Err(format!(
                "cannot add {} and {} ({loc})",
                lv.display_compact(),
                rv.display_compact()
            )),
        },
        BinOp::Sub => Ok(Value::Number(as_number(lv, &loc)? - as_number(rv, &loc)?)),
        BinOp::Mul => Ok(Value::Number(as_number(lv, &loc)? * as_number(rv, &loc)?)),
        BinOp::Div => {
            let a = as_number(lv, &loc)?;
            let b = as_number(rv, &loc)?;
            if b.abs() <= 1e-15 {
                return Err(format!("division by zero ({loc})"));
            }
            Ok(Value::Number(a / b))
        }
        BinOp::Lt => Ok(Value::Bool(as_number(lv, &loc)? < as_number(rv, &loc)?)),
        BinOp::Le => Ok(Value::Bool(as_number(lv, &loc)? <= as_number(rv, &loc)?)),
        BinOp::Gt => Ok(Value::Bool(as_number(lv, &loc)? > as_number(rv, &loc)?)),
        BinOp::Ge => Ok(Value::Bool(as_number(lv, &loc)? >= as_number(rv, &loc)?)),
        BinOp::Eq | BinOp::Ne => {
            let eq = match (lv, rv) {
                (Value::Number(a), Value::Number(b)) => (a - b).abs() <= 1e-9,
                (Value::Bool(a), Value::Bool(b)) => a == b,
                (Value::Str(a), Value::Str(b)) => a == b,
                (Value::Canvas, Value::Canvas) => true,
                _ => false,
            };
            Ok(Value::Bool(if op == BinOp::Eq { eq } else { !eq }))
        }
        BinOp::And | BinOp::Or => unreachable!("handled with short-circuiting"),
    }
}

/// Parses inline `_{sub}` and `^{sup}` markup in DSL `text(...)` strings and appends standard SVG
/// `<tspan>` children (with proportional `font-size` and baseline-restoring `dy` offsets).
/// Plain strings without `_{...}` or `^{...}` remain a single `Node::Text` child.
fn append_rich_text_children(el: &mut Element, content: &str, base_size: f64) {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Kind {
        Normal,
        Sub,
        Sup,
    }

    let mut segments: Vec<(Kind, String)> = Vec::new();
    let mut normal = String::new();
    let bytes = content.as_bytes();
    let mut i = 0;
    let mut has_rich = false;

    while i < bytes.len() {
        let b = bytes[i];
        if (b == b'_' || b == b'^') && i + 1 < bytes.len() && bytes[i + 1] == b'{' {
            if let Some(rel_end) = content[i + 2..].find('}') {
                let inner = &content[i + 2..i + 2 + rel_end];
                if !inner.is_empty() {
                    if !normal.is_empty() {
                        segments.push((Kind::Normal, std::mem::take(&mut normal)));
                    }
                    let kind = if b == b'_' { Kind::Sub } else { Kind::Sup };
                    segments.push((kind, inner.to_string()));
                    has_rich = true;
                    i += 2 + rel_end + 1;
                    continue;
                }
            }
        }
        let ch = content[i..].chars().next().unwrap();
        normal.push(ch);
        i += ch.len_utf8();
    }
    if !normal.is_empty() {
        segments.push((Kind::Normal, normal));
    }

    if !has_rich {
        el.children.push(Node::Text(content.to_string()));
        return;
    }

    let sub_size = base_size * 0.68;
    let sub_dy = base_size * 0.25;
    let sup_dy = -base_size * 0.34;
    let mut cur_dy = 0.0_f64;

    for (kind, text) in segments {
        let target_dy = match kind {
            Kind::Normal => 0.0,
            Kind::Sub => sub_dy,
            Kind::Sup => sup_dy,
        };
        let delta_dy = target_dy - cur_dy;
        cur_dy = target_dy;

        let mut span = Element::new("tspan");
        if matches!(kind, Kind::Sub | Kind::Sup) {
            span.set_attr("font-size", fmt_coord(sub_size, 4));
            span.set_attr("letter-spacing", "0");
        }
        if delta_dy.abs() > 1e-6 {
            span.set_attr("dy", fmt_coord(delta_dy, 4));
        }
        span.children.push(Node::Text(text));
        el.children.push(Node::Element(span));
    }
}

fn normalize_font_family(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "serif" | "latex" | "cm" | "cmr" | "computer modern" | "latin modern" => {
            "'Latin Modern Roman', 'CMU Serif', 'Computer Modern', Georgia, serif".to_string()
        }
        "sans" | "sans-serif" => "sans-serif".to_string(),
        _ => raw.trim().to_string(),
    }
}
