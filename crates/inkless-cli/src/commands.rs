//! Modern AI-agent CLI subcommands (`eval`, `actions`, `inspect`, `lint`, `convert`, `mcp`).

use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use inkless_actions::{
    find_library_entry, fmt_coord, format_query_all, list_library_entries, resolve_input_path,
    run_actions, ActionExportArea, ExportRequest, LibraryEntry, Session,
};
use inkless_dsl::{eval_script, EvalOptions};
use inkless_mcp::{
    execute_export, export_audit, infer_export_format, run_stdio, JsonValue, McpServerConfig,
};
use inkless_svg::{Color, Document, LintSeverity, Rect};

use crate::inkscape::read_input_svg;

/// `inkless eval [script.ink] [--in input.svg|library:<id>] [--strict | --no-strict] [--out a.svg,b.png,c.pdf] [--plain] [--optimized] [--audit audit.png] [--dpi 96] [--json]`
pub fn run_eval(
    args: &[String],
    stdin_bytes: Option<&[u8]>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let mut script_path: Option<String> = None;
    let mut in_svg: Option<String> = None;
    let mut strict = true;
    let mut out_paths: Vec<String> = Vec::new();
    let mut plain = false;
    let mut optimized = false;
    let mut audit_path: Option<String> = None;
    let mut dpi = 96.0f64;
    let mut json_mode = false;

    let mut i = 0usize;
    while i < args.len() {
        let (flag, inline) = split_long_flag(&args[i]);
        let mut next_val = |name: &str| -> Result<String, String> {
            if let Some(v) = inline {
                Ok(v.to_string())
            } else if i + 1 < args.len() {
                i += 1;
                Ok(args[i].clone())
            } else {
                Err(format!("missing value for {name}"))
            }
        };

        match flag {
            "--in" | "-i" => match next_val(flag) {
                Ok(v) => in_svg = Some(v),
                Err(e) => return fail(err, &e, 1),
            },
            "--strict" => strict = true,
            "--no-strict" => strict = false,
            "--out" | "-o" => match next_val(flag) {
                Ok(v) => push_csv_paths(&v, &mut out_paths),
                Err(e) => return fail(err, &e, 1),
            },
            "--plain" => plain = true,
            "--optimized" => optimized = true,
            "--audit" => match next_val(flag) {
                Ok(v) => audit_path = Some(v),
                Err(e) => return fail(err, &e, 1),
            },
            "--dpi" => match next_val(flag).and_then(|v| parse_positive_f64(&v, "--dpi")) {
                Ok(v) => dpi = v,
                Err(e) => return fail(err, &e, 1),
            },
            "--json" => json_mode = true,
            "-" => script_path = Some("-".to_string()),
            other if other.starts_with('-') => {
                return fail(err, &format!("unrecognized option '{other}' for eval"), 1);
            }
            pos => {
                if script_path.is_none() {
                    script_path = Some(pos.to_string());
                } else {
                    return fail(err, &format!("unexpected argument '{pos}' for eval"), 1);
                }
            }
        }
        i += 1;
    }

    let script = match read_script(script_path.as_deref(), stdin_bytes) {
        Ok(s) => s,
        Err(e) => return fail(err, &e, 1),
    };

    let mut session = match in_svg {
        Some(ref path) => {
            let resolved = match resolve_input_path(path) {
                Ok(p) => p,
                Err(e) => return fail(err, &e, 1),
            };
            let raw = match fs::read_to_string(&resolved) {
                Ok(s) => s,
                Err(e) => return fail(err, &format!("failed to read '{path}': {e}"), 1),
            };
            match Session::from_svg(&raw) {
                Ok(s) => s,
                Err(e) => return fail(err, &e, 1),
            }
        }
        None => Session::new(Document::new(800.0, 600.0)),
    };

    let report = match eval_script(&mut session, &script, EvalOptions { strict }) {
        Ok(r) => r,
        Err(e) => {
            let code = if strict && e.contains("assertion failed") {
                3
            } else {
                1
            };
            if json_mode {
                let obj = JsonValue::object(vec![
                    ("ok", JsonValue::Bool(false)),
                    ("exit_code", JsonValue::from(code as i64)),
                    ("error", JsonValue::from(e.as_str())),
                ]);
                let _ = writeln!(err, "{}", obj.to_json_string());
            } else {
                let _ = writeln!(err, "error: {e}");
            }
            return code;
        }
    };

    let doc = session.document();
    let mut exported = Vec::new();
    for path in &out_paths {
        let req = ExportRequest {
            filename: Some(path.clone()),
            format: infer_export_format(path, plain, optimized),
            area: ActionExportArea::Page,
            dpi,
            width: None,
            height: None,
            export_id: None,
            export_id_only: false,
            background: None,
            text_to_path: false,
        };
        match execute_export(doc, &req, None) {
            Ok(bytes) => {
                if path == "-" {
                    if let Err(e) = out.write_all(&bytes) {
                        return fail(err, &format!("stdout write error: {e}"), 1);
                    }
                }
                exported.push((path.clone(), bytes.len()));
            }
            Err(e) => return fail(err, &e, 1),
        }
    }

    if let Some(ref apath) = audit_path {
        match write_audit_file(doc, apath, 800) {
            Ok(sz) => exported.push((apath.clone(), sz)),
            Err(e) => return fail(err, &e, 1),
        }
    }

    if json_mode {
        let mut fields = vec![
            ("ok".to_string(), JsonValue::Bool(true)),
            (
                "canvas".to_string(),
                JsonValue::Array(vec![
                    JsonValue::from(round4(doc.width())),
                    JsonValue::from(round4(doc.height())),
                ]),
            ),
            ("created".to_string(), str_array(&report.created_ids)),
            ("modified".to_string(), str_array(&report.modified_ids)),
            ("deleted".to_string(), str_array(&report.deleted_ids)),
            (
                "assertions_passed".to_string(),
                JsonValue::from(report.assertions_passed),
            ),
        ];
        if !report.warnings.is_empty() {
            fields.push(("warnings".to_string(), str_array(&report.warnings)));
        }
        if !report.lint_issues.is_empty() {
            fields.push(("lint".to_string(), lint_json(&report.lint_issues)));
        }
        if !exported.is_empty() {
            fields.push((
                "exported".to_string(),
                JsonValue::Array(
                    exported
                        .iter()
                        .map(|(p, b)| {
                            JsonValue::object(vec![
                                ("path", JsonValue::from(p.as_str())),
                                ("bytes", JsonValue::from(*b)),
                            ])
                        })
                        .collect(),
                ),
            ));
        }
        let _ = writeln!(out, "{}", JsonValue::Object(fields).to_json_string());
    } else if !out_paths.iter().any(|p| p == "-") {
        let _ = writeln!(
            out,
            "ok canvas={}x{} created={} modified={} deleted={} assertions={} lint={}",
            fmt_coord(doc.width(), 4),
            fmt_coord(doc.height(), 4),
            report.created_ids.len(),
            report.modified_ids.len(),
            report.deleted_ids.len(),
            report.assertions_passed,
            report.lint_issues.len()
        );
        for w in &report.warnings {
            let _ = writeln!(err, "warn: {w}");
        }
    }

    0
}

/// `inkless actions <input.svg> --actions "..." [-o out.svg] [--plain] [--optimized] [--dpi 96]`
pub fn run_actions_cmd(
    args: &[String],
    stdin_bytes: Option<&[u8]>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let mut input: Option<String> = None;
    let mut actions_str: Option<String> = None;
    let mut out_path: Option<String> = None;
    let mut plain = false;
    let mut optimized = false;
    let mut dpi = 96.0f64;

    let mut i = 0usize;
    while i < args.len() {
        let (flag, inline) = split_long_flag(&args[i]);
        let mut next_val = |name: &str| -> Result<String, String> {
            if let Some(v) = inline {
                Ok(v.to_string())
            } else if i + 1 < args.len() {
                i += 1;
                Ok(args[i].clone())
            } else {
                Err(format!("missing value for {name}"))
            }
        };

        match flag {
            "--actions" | "-a" => match next_val(flag) {
                Ok(v) => actions_str = Some(v),
                Err(e) => return fail(err, &e, 1),
            },
            "-o" | "--out" | "--export-filename" => match next_val(flag) {
                Ok(v) => out_path = Some(v),
                Err(e) => return fail(err, &e, 1),
            },
            "--plain" => plain = true,
            "--optimized" => optimized = true,
            "--dpi" => match next_val(flag).and_then(|v| parse_positive_f64(&v, "--dpi")) {
                Ok(v) => dpi = v,
                Err(e) => return fail(err, &e, 1),
            },
            "-" => input = Some("-".to_string()),
            other if other.starts_with('-') => {
                return fail(
                    err,
                    &format!("unrecognized option '{other}' for actions"),
                    1,
                );
            }
            pos => {
                if input.is_none() {
                    input = Some(pos.to_string());
                } else {
                    return fail(err, &format!("unexpected argument '{pos}' for actions"), 1);
                }
            }
        }
        i += 1;
    }

    let Some(actions) = actions_str else {
        return fail(err, "missing required --actions \"...\" argument", 1);
    };
    let raw = match read_input_svg(input.as_deref(), false, stdin_bytes) {
        Ok(s) => s,
        Err(e) => return fail(err, &e, 1),
    };
    let mut session = match Session::from_svg(&raw) {
        Ok(s) => s,
        Err(e) => return fail(err, &e, 1),
    };

    let act_out = match run_actions(&mut session, &actions) {
        Ok(o) => o,
        Err(e) => return fail(err, &e, 1),
    };

    for q in &act_out.queries {
        let _ = writeln!(out, "{q}");
    }
    for log in &act_out.logs {
        let _ = writeln!(out, "{log}");
    }

    let mut did_export = false;
    for req in &act_out.exports {
        did_export = true;
        match execute_export(session.document(), req, None) {
            Ok(bytes) => {
                if req.filename.as_deref() == Some("-") {
                    let _ = out.write_all(&bytes);
                }
            }
            Err(e) => return fail(err, &e, 1),
        }
    }

    if !did_export {
        if let Some(path) = out_path {
            let req = ExportRequest {
                filename: Some(path.clone()),
                format: infer_export_format(&path, plain, optimized),
                area: ActionExportArea::Page,
                dpi,
                width: None,
                height: None,
                export_id: None,
                export_id_only: false,
                background: None,
                text_to_path: false,
            };
            match execute_export(session.document(), &req, None) {
                Ok(bytes) => {
                    if path == "-" {
                        let _ = out.write_all(&bytes);
                    }
                }
                Err(e) => return fail(err, &e, 1),
            }
        }
    }

    0
}

/// `inkless inspect <input.svg> [--id <id>] [--query-all] [--layers] [--json]`
pub fn run_inspect(
    args: &[String],
    stdin_bytes: Option<&[u8]>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let mut input: Option<String> = None;
    let mut target_id: Option<String> = None;
    let mut query_all = false;
    let mut layers = false;
    let mut json_mode = false;

    let mut i = 0usize;
    while i < args.len() {
        let (flag, inline) = split_long_flag(&args[i]);
        let mut next_val = |name: &str| -> Result<String, String> {
            if let Some(v) = inline {
                Ok(v.to_string())
            } else if i + 1 < args.len() {
                i += 1;
                Ok(args[i].clone())
            } else {
                Err(format!("missing value for {name}"))
            }
        };

        match flag {
            "--id" => match next_val(flag) {
                Ok(v) => target_id = Some(v),
                Err(e) => return fail(err, &e, 1),
            },
            "--query-all" => query_all = true,
            "--layers" => layers = true,
            "--json" => json_mode = true,
            "-" => input = Some("-".to_string()),
            other if other.starts_with('-') => {
                return fail(
                    err,
                    &format!("unrecognized option '{other}' for inspect"),
                    1,
                );
            }
            pos => {
                if input.is_none() {
                    input = Some(pos.to_string());
                } else {
                    return fail(err, &format!("unexpected argument '{pos}' for inspect"), 1);
                }
            }
        }
        i += 1;
    }

    let raw = match read_input_svg(input.as_deref(), false, stdin_bytes) {
        Ok(s) => s,
        Err(e) => return fail(err, &e, 1),
    };
    let doc = match Document::parse(&raw) {
        Ok(d) => d,
        Err(e) => return fail(err, &e, 1),
    };

    if let Some(ref raw_id) = target_id {
        let clean = raw_id.trim().strip_prefix('#').unwrap_or(raw_id.trim());
        let Some(elem) = doc.find_by_id(clean) else {
            return fail(err, &format!("element '#{clean}' not found"), 1);
        };
        let geom = doc.query_id(clean);
        if json_mode {
            let mut fields = vec![
                ("id".to_string(), JsonValue::from(clean)),
                ("tag".to_string(), JsonValue::from(elem.tag.as_str())),
            ];
            if let Some(g) = geom {
                fields.push(("geom_bbox".to_string(), rect_json(g.geom_bbox)));
                fields.push(("visual_bbox".to_string(), rect_json(g.visual_bbox)));
            }
            let attrs: Vec<(String, JsonValue)> = elem
                .attrs
                .iter()
                .map(|(k, v)| (k.clone(), JsonValue::from(v.as_str())))
                .collect();
            fields.push(("attrs".to_string(), JsonValue::Object(attrs)));
            let txt = elem.text_content();
            if !txt.trim().is_empty() {
                fields.push(("text".to_string(), JsonValue::from(txt)));
            }
            let _ = writeln!(out, "{}", JsonValue::Object(fields).to_json_string());
        } else {
            let _ = writeln!(out, "id={clean} tag=<{}>", elem.tag);
            if let Some(g) = geom {
                let b = g.visual_bbox;
                let _ = writeln!(
                    out,
                    "visual_bbox={},{},{},{}",
                    fmt_coord(b.min_x, 4),
                    fmt_coord(b.min_y, 4),
                    fmt_coord(b.width(), 4),
                    fmt_coord(b.height(), 4)
                );
            }
            for (k, v) in &elem.attrs {
                let _ = writeln!(out, "  {k}={v}");
            }
        }
        return 0;
    }

    if query_all {
        if json_mode {
            let arr: Vec<JsonValue> = doc
                .query_all()
                .into_iter()
                .filter(|g| !g.id.is_empty())
                .map(|g| {
                    JsonValue::object(vec![
                        ("id", JsonValue::from(g.id.as_str())),
                        ("tag", JsonValue::from(g.tag.as_str())),
                        ("geom_bbox", rect_json(g.geom_bbox)),
                        ("visual_bbox", rect_json(g.visual_bbox)),
                    ])
                })
                .collect();
            let _ = writeln!(out, "{}", JsonValue::Array(arr).to_json_string());
        } else {
            let csv = format_query_all(&doc);
            if !csv.is_empty() {
                let _ = writeln!(out, "{csv}");
            }
        }
        return 0;
    }

    if layers {
        let ls = doc.layers();
        if json_mode {
            let arr: Vec<JsonValue> = ls
                .into_iter()
                .map(|(id, label)| {
                    JsonValue::object(vec![
                        ("id", JsonValue::from(id)),
                        ("label", JsonValue::from(label)),
                    ])
                })
                .collect();
            let _ = writeln!(out, "{}", JsonValue::Array(arr).to_json_string());
        } else {
            for (id, label) in ls {
                let _ = writeln!(out, "{id}\t{label}");
            }
        }
        return 0;
    }

    // Default document summary.
    let vb = doc.view_box();
    let db = doc.drawing_bbox();
    let elem_count = doc.all_drawable_ids().len();
    let ls = doc.layers();
    let issues = doc.lint();
    if json_mode {
        let obj = JsonValue::object(vec![
            (
                "canvas",
                JsonValue::Array(vec![
                    JsonValue::from(round4(doc.width())),
                    JsonValue::from(round4(doc.height())),
                ]),
            ),
            ("view_box", rect_json(vb)),
            ("drawing_bbox", rect_json(db)),
            ("elements", JsonValue::from(elem_count)),
            (
                "layers",
                JsonValue::Array(
                    ls.into_iter()
                        .map(|(id, lbl)| {
                            JsonValue::Array(vec![JsonValue::from(id), JsonValue::from(lbl)])
                        })
                        .collect(),
                ),
            ),
            ("lint_issues", JsonValue::from(issues.len())),
        ]);
        let _ = writeln!(out, "{}", obj.to_json_string());
    } else {
        let _ = writeln!(
            out,
            "canvas={}x{} viewBox={},{},{},{} drawing={},{},{},{} elements={} layers={} lint={}",
            fmt_coord(doc.width(), 4),
            fmt_coord(doc.height(), 4),
            fmt_coord(vb.min_x, 4),
            fmt_coord(vb.min_y, 4),
            fmt_coord(vb.width(), 4),
            fmt_coord(vb.height(), 4),
            fmt_coord(db.min_x, 4),
            fmt_coord(db.min_y, 4),
            fmt_coord(db.width(), 4),
            fmt_coord(db.height(), 4),
            elem_count,
            ls.len(),
            issues.len(),
        );
    }
    0
}

/// `inkless lint <input.svg> [--json] [--strict]`
pub fn run_lint(
    args: &[String],
    stdin_bytes: Option<&[u8]>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let mut input: Option<String> = None;
    let mut json_mode = false;
    let mut strict = false;

    for arg in args {
        match arg.as_str() {
            "--json" => json_mode = true,
            "--strict" => strict = true,
            "-" => input = Some("-".to_string()),
            other if other.starts_with('-') => {
                return fail(err, &format!("unrecognized option '{other}' for lint"), 1);
            }
            pos => {
                if input.is_none() {
                    input = Some(pos.to_string());
                } else {
                    return fail(err, &format!("unexpected argument '{pos}' for lint"), 1);
                }
            }
        }
    }

    let raw = match read_input_svg(input.as_deref(), false, stdin_bytes) {
        Ok(s) => s,
        Err(e) => return fail(err, &e, 1),
    };
    let doc = match Document::parse(&raw) {
        Ok(d) => d,
        Err(e) => return fail(err, &e, 1),
    };

    let issues = doc.lint();
    let error_count = issues
        .iter()
        .filter(|i| i.severity == LintSeverity::Error)
        .count();
    let warning_count = issues
        .iter()
        .filter(|i| i.severity == LintSeverity::Warning)
        .count();

    if json_mode {
        let obj = JsonValue::object(vec![
            ("clean", JsonValue::Bool(issues.is_empty())),
            ("errors", JsonValue::from(error_count)),
            ("warnings", JsonValue::from(warning_count)),
            ("issues", lint_json(&issues)),
        ]);
        let _ = writeln!(out, "{}", obj.to_json_string());
    } else if issues.is_empty() {
        let _ = writeln!(out, "clean");
    } else {
        for issue in &issues {
            let sev = match issue.severity {
                LintSeverity::Error => "ERROR",
                LintSeverity::Warning => "WARN",
                LintSeverity::Info => "INFO",
            };
            if let Some(ref eid) = issue.element_id {
                let _ = writeln!(out, "[{sev}] {} (#{eid}): {}", issue.code, issue.message);
            } else {
                let _ = writeln!(out, "[{sev}] {}: {}", issue.code, issue.message);
            }
        }
    }

    if strict && error_count > 0 {
        2
    } else {
        0
    }
}

/// `inkless convert <input.svg> -o out1.png,out2.pdf,out3.svg [--plain] [--optimized] [--area page|drawing] [--dpi 96] [--width W] [--height H] [--bg COLOR] [--text-to-path] [--audit audit.png]`
pub fn run_convert(
    args: &[String],
    stdin_bytes: Option<&[u8]>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let mut input: Option<String> = None;
    let mut out_paths: Vec<String> = Vec::new();
    let mut plain = false;
    let mut optimized = false;
    let mut area = ActionExportArea::Page;
    let mut dpi = 96.0f64;
    let mut width: Option<u32> = None;
    let mut height: Option<u32> = None;
    let mut bg: Option<Color> = None;
    let mut text_to_path = false;
    let mut audit_path: Option<String> = None;

    let mut i = 0usize;
    while i < args.len() {
        let (flag, inline) = split_long_flag(&args[i]);
        let mut next_val = |name: &str| -> Result<String, String> {
            if let Some(v) = inline {
                Ok(v.to_string())
            } else if i + 1 < args.len() {
                i += 1;
                Ok(args[i].clone())
            } else {
                Err(format!("missing value for {name}"))
            }
        };

        match flag {
            "-o" | "--out" | "--output" => match next_val(flag) {
                Ok(v) => push_csv_paths(&v, &mut out_paths),
                Err(e) => return fail(err, &e, 1),
            },
            "--plain" => plain = true,
            "--optimized" => optimized = true,
            "--area" => match next_val(flag) {
                Ok(v) => match v.trim().to_ascii_lowercase().as_str() {
                    "page" => area = ActionExportArea::Page,
                    "drawing" => area = ActionExportArea::Drawing,
                    other => {
                        return fail(
                            err,
                            &format!("invalid --area '{other}' (expected 'page' or 'drawing')"),
                            1,
                        );
                    }
                },
                Err(e) => return fail(err, &e, 1),
            },
            "--dpi" => match next_val(flag).and_then(|v| parse_positive_f64(&v, "--dpi")) {
                Ok(v) => dpi = v,
                Err(e) => return fail(err, &e, 1),
            },
            "--width" | "-w" => {
                match next_val(flag).and_then(|v| parse_positive_u32(&v, "--width")) {
                    Ok(v) => width = Some(v),
                    Err(e) => return fail(err, &e, 1),
                }
            }
            "--height" | "-h" => {
                match next_val(flag).and_then(|v| parse_positive_u32(&v, "--height")) {
                    Ok(v) => height = Some(v),
                    Err(e) => return fail(err, &e, 1),
                }
            }
            "--bg" | "--background" => match next_val(flag) {
                Ok(v) => match Color::parse(&v) {
                    Some(c) => bg = Some(c),
                    None => return fail(err, &format!("invalid --bg color '{v}'"), 1),
                },
                Err(e) => return fail(err, &e, 1),
            },
            "--text-to-path" => text_to_path = true,
            "--audit" => match next_val(flag) {
                Ok(v) => audit_path = Some(v),
                Err(e) => return fail(err, &e, 1),
            },
            "-" => input = Some("-".to_string()),
            other if other.starts_with('-') => {
                return fail(
                    err,
                    &format!("unrecognized option '{other}' for convert"),
                    1,
                );
            }
            pos => {
                if input.is_none() {
                    input = Some(pos.to_string());
                } else {
                    return fail(err, &format!("unexpected argument '{pos}' for convert"), 1);
                }
            }
        }
        i += 1;
    }

    if out_paths.is_empty() && audit_path.is_none() {
        return fail(err, "convert requires -o <paths> or --audit <audit.png>", 1);
    }

    let raw = match read_input_svg(input.as_deref(), false, stdin_bytes) {
        Ok(s) => s,
        Err(e) => return fail(err, &e, 1),
    };
    let doc = match Document::parse(&raw) {
        Ok(d) => d,
        Err(e) => return fail(err, &e, 1),
    };

    for path in &out_paths {
        let req = ExportRequest {
            filename: Some(path.clone()),
            format: infer_export_format(path, plain, optimized),
            area,
            dpi,
            width,
            height,
            export_id: None,
            export_id_only: false,
            background: bg,
            text_to_path,
        };
        match execute_export(&doc, &req, None) {
            Ok(bytes) => {
                if path == "-" {
                    if let Err(e) = out.write_all(&bytes) {
                        return fail(err, &format!("stdout write error: {e}"), 1);
                    }
                }
            }
            Err(e) => return fail(err, &e, 1),
        }
    }

    if let Some(ref apath) = audit_path {
        if let Err(e) = write_audit_file(&doc, apath, 800) {
            return fail(err, &e, 1);
        }
    }

    0
}

/// `inkless mcp [--root <dir>]`
pub fn run_mcp(args: &[String], err: &mut dyn Write) -> i32 {
    let mut roots: Vec<PathBuf> = Vec::new();
    let mut i = 0usize;
    while i < args.len() {
        let (flag, inline) = split_long_flag(&args[i]);
        match flag {
            "--root" => {
                let val = if let Some(v) = inline {
                    v.to_string()
                } else if i + 1 < args.len() {
                    i += 1;
                    args[i].clone()
                } else {
                    return fail(err, "missing directory path for --root", 1);
                };
                roots.push(PathBuf::from(val));
            }
            other => {
                return fail(err, &format!("unrecognized option '{other}' for mcp"), 1);
            }
        }
        i += 1;
    }

    match run_stdio(McpServerConfig { roots }) {
        Ok(()) => 0,
        Err(e) => fail(err, &e, 1),
    }
}

fn read_script(path: Option<&str>, stdin_bytes: Option<&[u8]>) -> Result<String, String> {
    match path {
        None | Some("-") => {
            if let Some(bytes) = stdin_bytes {
                String::from_utf8(bytes.to_vec())
                    .map_err(|e| format!("invalid UTF-8 on stdin: {e}"))
            } else {
                let mut buf = String::new();
                io::stdin()
                    .read_to_string(&mut buf)
                    .map_err(|e| format!("failed to read script from stdin: {e}"))?;
                Ok(buf)
            }
        }
        Some(p) => fs::read_to_string(p).map_err(|e| format!("failed to read '{p}': {e}")),
    }
}

fn write_audit_file(doc: &Document, path_str: &str, size: u32) -> Result<usize, String> {
    let png = export_audit(doc, size)?;
    let path = Path::new(path_str);
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("failed to create '{}': {e}", parent.display()))?;
        }
    }
    fs::write(path, &png).map_err(|e| format!("failed to write '{}': {e}", path.display()))?;
    Ok(png.len())
}

fn split_long_flag(arg: &str) -> (&str, Option<&str>) {
    if arg.starts_with("--") {
        match arg.split_once('=') {
            Some((f, v)) => (f, Some(v)),
            None => (arg, None),
        }
    } else {
        (arg, None)
    }
}

fn push_csv_paths(raw: &str, dest: &mut Vec<String>) {
    for part in raw.split(',') {
        let trimmed = part.trim();
        if !trimmed.is_empty() {
            dest.push(trimmed.to_string());
        }
    }
}

fn parse_positive_f64(raw: &str, flag: &str) -> Result<f64, String> {
    let v: f64 = raw
        .parse()
        .map_err(|_| format!("invalid {flag} value '{raw}'"))?;
    if !v.is_finite() || v <= 0.0 {
        return Err(format!("{flag} must be a positive number"));
    }
    Ok(v)
}

fn parse_positive_u32(raw: &str, flag: &str) -> Result<u32, String> {
    let v: u32 = raw
        .parse()
        .map_err(|_| format!("invalid {flag} value '{raw}'"))?;
    if v == 0 {
        return Err(format!("{flag} must be > 0"));
    }
    Ok(v)
}

fn lint_json(issues: &[inkless_svg::LintIssue]) -> JsonValue {
    JsonValue::Array(
        issues
            .iter()
            .map(|i| {
                let sev = match i.severity {
                    LintSeverity::Error => "error",
                    LintSeverity::Warning => "warning",
                    LintSeverity::Info => "info",
                };
                let mut entries = vec![
                    ("code".to_string(), JsonValue::from(i.code.as_str())),
                    ("severity".to_string(), JsonValue::from(sev)),
                ];
                if let Some(ref eid) = i.element_id {
                    entries.push(("id".to_string(), JsonValue::from(eid.as_str())));
                }
                entries.push(("message".to_string(), JsonValue::from(i.message.as_str())));
                JsonValue::Object(entries)
            })
            .collect(),
    )
}

fn rect_json(r: Rect) -> JsonValue {
    if r.is_empty() {
        JsonValue::Array(vec![
            JsonValue::from(0.0),
            JsonValue::from(0.0),
            JsonValue::from(0.0),
            JsonValue::from(0.0),
        ])
    } else {
        JsonValue::Array(vec![
            JsonValue::from(round4(r.min_x)),
            JsonValue::from(round4(r.min_y)),
            JsonValue::from(round4(r.width())),
            JsonValue::from(round4(r.height())),
        ])
    }
}

fn str_array(items: &[String]) -> JsonValue {
    JsonValue::Array(items.iter().map(|s| JsonValue::from(s.as_str())).collect())
}

fn round4(v: f64) -> f64 {
    if !v.is_finite() {
        return 0.0;
    }
    let r = (v * 10_000.0).round() / 10_000.0;
    if r == 0.0 {
        0.0
    } else {
        r
    }
}

fn fail(err: &mut dyn Write, msg: &str, code: i32) -> i32 {
    let _ = writeln!(err, "error: {msg}");
    code
}

/// `inkless library list [--category CAT] [--json]`
/// `inkless library info <id> [--json]`
pub fn run_library(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let sub = args.first().map(String::as_str).unwrap_or("list");
    let rest = if args.is_empty() { &[][..] } else { &args[1..] };

    match sub {
        "list" | "ls" => {
            let mut category: Option<String> = None;
            let mut json_mode = false;
            let mut i = 0usize;
            while i < rest.len() {
                let (flag, inline) = split_long_flag(&rest[i]);
                match flag {
                    "--json" => json_mode = true,
                    "--category" | "-c" => {
                        if let Some(v) = inline {
                            category = Some(v.to_string());
                        } else if i + 1 < rest.len() {
                            i += 1;
                            category = Some(rest[i].clone());
                        } else {
                            return fail(err, "missing value for --category", 1);
                        }
                    }
                    other => {
                        return fail(
                            err,
                            &format!("unrecognized option '{other}' for library list"),
                            1,
                        );
                    }
                }
                i += 1;
            }

            let mut entries = match list_library_entries() {
                Ok(e) => e,
                Err(e) => return fail(err, &e, 1),
            };
            if let Some(ref cat) = category {
                entries.retain(|e| e.category.eq_ignore_ascii_case(cat));
            }

            if json_mode {
                let obj = JsonValue::object(vec![
                    ("count", JsonValue::from(entries.len())),
                    (
                        "items",
                        JsonValue::Array(entries.iter().map(library_entry_json).collect()),
                    ),
                ]);
                let _ = writeln!(out, "{}", obj.to_json_string());
            } else if entries.is_empty() {
                let _ = writeln!(out, "(no base SVGs found)");
            } else {
                for e in &entries {
                    let dims = match (e.width, e.height) {
                        (Some(w), Some(h)) => {
                            format!("{}x{}", fmt_coord(w, 2), fmt_coord(h, 2))
                        }
                        _ => "-".to_string(),
                    };
                    let regions = e
                        .regions
                        .map(|n| format!(" ({n} regions)"))
                        .unwrap_or_default();
                    let _ = writeln!(
                        out,
                        "{:<24} {:<8} {}{}  {}",
                        e.id, e.category, dims, regions, e.title
                    );
                }
            }
            0
        }
        "info" | "show" => {
            let mut id: Option<String> = None;
            let mut json_mode = false;
            for arg in rest {
                match arg.as_str() {
                    "--json" => json_mode = true,
                    other if other.starts_with('-') => {
                        return fail(
                            err,
                            &format!("unrecognized option '{other}' for library info"),
                            1,
                        );
                    }
                    pos => {
                        if id.is_none() {
                            id = Some(pos.to_string());
                        } else {
                            return fail(
                                err,
                                &format!("unexpected argument '{pos}' for library info"),
                                1,
                            );
                        }
                    }
                }
            }
            let Some(target) = id else {
                return fail(err, "usage: inkless library info <id> [--json]", 1);
            };
            let entry = match find_library_entry(&target) {
                Ok(e) => e,
                Err(e) => return fail(err, &e, 1),
            };
            if json_mode {
                let _ = writeln!(out, "{}", library_entry_json(&entry).to_json_string());
            } else {
                let _ = writeln!(out, "id:          {}", entry.id);
                let _ = writeln!(out, "title:       {}", entry.title);
                let _ = writeln!(out, "category:    {}", entry.category);
                let _ = writeln!(out, "path:        {}", entry.path.display());
                if let (Some(w), Some(h)) = (entry.width, entry.height) {
                    let _ = writeln!(out, "dimensions:  {}x{}", fmt_coord(w, 2), fmt_coord(h, 2));
                }
                if let Some(n) = entry.regions {
                    let _ = writeln!(out, "regions:     {n}");
                }
                if let Some(ref s) = entry.source {
                    let _ = writeln!(out, "source:      {s}");
                }
                if let Some(ref schema) = entry.id_schema {
                    let _ = writeln!(out, "id_schema:   {schema}");
                }
                if !entry.layers.is_empty() {
                    let _ = writeln!(out, "layers:      {}", entry.layers.join(", "));
                }
                if !entry.tags.is_empty() {
                    let _ = writeln!(out, "tags:        {}", entry.tags.join(", "));
                }
                let _ = writeln!(out, "dsl:         use_base(\"{}\")", entry.id);
                let _ = writeln!(out, "cli_ref:     library:{}", entry.id);
            }
            0
        }
        other => fail(
            err,
            &format!("unknown library subcommand '{other}' (expected 'list' or 'info')"),
            1,
        ),
    }
}

fn library_entry_json(e: &LibraryEntry) -> JsonValue {
    let mut fields = vec![
        ("id".to_string(), JsonValue::from(e.id.as_str())),
        ("title".to_string(), JsonValue::from(e.title.as_str())),
        ("category".to_string(), JsonValue::from(e.category.as_str())),
        ("rel_path".to_string(), JsonValue::from(e.rel_path.as_str())),
        (
            "path".to_string(),
            JsonValue::from(e.path.to_string_lossy().as_ref()),
        ),
    ];
    if let (Some(w), Some(h)) = (e.width, e.height) {
        fields.push((
            "dimensions".to_string(),
            JsonValue::Array(vec![JsonValue::from(round4(w)), JsonValue::from(round4(h))]),
        ));
    }
    if let Some(r) = e.regions {
        fields.push(("regions".to_string(), JsonValue::from(r)));
    }
    if let Some(ref s) = e.source {
        fields.push(("source".to_string(), JsonValue::from(s.as_str())));
    }
    if let Some(ref a) = e.attribution {
        fields.push(("attribution".to_string(), JsonValue::from(a.as_str())));
    }
    if let Some(ref schema) = e.id_schema {
        fields.push(("id_schema".to_string(), JsonValue::from(schema.as_str())));
    }
    if !e.layers.is_empty() {
        fields.push(("layers".to_string(), str_array(&e.layers)));
    }
    if !e.tags.is_empty() {
        fields.push(("tags".to_string(), str_array(&e.tags)));
    }
    JsonValue::Object(fields)
}
