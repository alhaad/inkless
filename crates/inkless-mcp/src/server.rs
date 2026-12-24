//! Pure-Rust stdio JSON-RPC 2.0 MCP server with 4 ultra-compact vector tools
//! (`eval`, `inspect`, `tx`, `export`).

use std::collections::HashSet;
use std::fs;
use std::io::{self, BufRead, Write};
use std::path::PathBuf;

use inkless_actions::{
    format_query_all, load_library_svg, run_actions, strip_library_prefix, ActionExportArea,
    ExportFormat, ExportRequest, Session,
};
use inkless_dsl::{eval_script, EvalOptions};
use inkless_svg::{Color, Document, LintIssue, LintSeverity, Rect, SvgFormat};

use crate::export::{execute_export, export_audit, infer_export_format};
use crate::json::{base64_encode, parse_json, JsonValue};
use crate::sandbox::PathPolicy;

const PROTOCOL_VERSION: &str = "2024-11-05";
const SERVER_NAME: &str = "inkless-mcp";
const SERVER_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Configuration for [`McpServer`] and [`run_stdio`].
#[derive(Clone, Debug, Default)]
pub struct McpServerConfig {
    /// Allowed filesystem root directories. When empty, normal filesystem access is permitted.
    pub roots: Vec<PathBuf>,
}

/// Stateful MCP server holding a live transactional [`Session`] and [`PathPolicy`].
pub struct McpServer {
    session: Session,
    policy: PathPolicy,
}

impl McpServer {
    /// Creates a new MCP server initialized with a blank 800×600 SVG document.
    pub fn new(config: McpServerConfig) -> Self {
        Self {
            session: Session::new(Document::new(800.0, 600.0)),
            policy: PathPolicy::from_roots_and_env(config.roots),
        }
    }

    /// Creates a new MCP server with an explicit [`PathPolicy`] (ignoring environment variables).
    pub fn with_policy(policy: PathPolicy) -> Self {
        Self {
            session: Session::new(Document::new(800.0, 600.0)),
            policy,
        }
    }

    /// Returns a reference to the active [`Session`].
    pub fn session(&self) -> &Session {
        &self.session
    }

    /// Returns a reference to the configured [`PathPolicy`].
    pub fn policy(&self) -> &PathPolicy {
        &self.policy
    }

    /// Processes a single JSON-RPC 2.0 message string and returns an optional serialized response.
    ///
    /// Notifications (messages without an `id` or `notifications/*`) return `None`.
    pub fn handle_message(&mut self, line: &str) -> Option<String> {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            return None;
        }

        let req = match parse_json(trimmed) {
            Ok(v) => v,
            Err(e) => {
                return Some(
                    jsonrpc_error(JsonValue::Null, -32700, &format!("parse error: {e}"))
                        .to_json_string(),
                );
            }
        };

        let id = req.get("id").cloned();
        let method = match req.get("method").and_then(JsonValue::as_str) {
            Some(m) => m,
            None => {
                // Ignore JSON-RPC responses or malformed notifications without id.
                return id.map(|req_id| {
                    jsonrpc_error(req_id, -32600, "invalid request: missing 'method'")
                        .to_json_string()
                });
            }
        };

        if method == "notifications/initialized" || method.starts_with("notifications/") {
            return None;
        }

        // Notifications with no id require no response.
        let req_id = id?;
        let params = req.get("params");

        let resp = match method {
            "initialize" => jsonrpc_result(
                req_id,
                JsonValue::object(vec![
                    ("protocolVersion", JsonValue::from(PROTOCOL_VERSION)),
                    (
                        "capabilities",
                        JsonValue::object(vec![("tools", JsonValue::Object(Vec::new()))]),
                    ),
                    (
                        "serverInfo",
                        JsonValue::object(vec![
                            ("name", JsonValue::from(SERVER_NAME)),
                            ("version", JsonValue::from(SERVER_VERSION)),
                        ]),
                    ),
                ]),
            ),
            "ping" => jsonrpc_result(req_id, JsonValue::Object(Vec::new())),
            "tools/list" => jsonrpc_result(
                req_id,
                JsonValue::object(vec![("tools", tools_schema_json())]),
            ),
            "tools/call" => self.handle_tools_call(req_id, params),
            _ => jsonrpc_error(req_id, -32601, &format!("method not found: {method}")),
        };

        Some(resp.to_json_string())
    }

    fn handle_tools_call(&mut self, req_id: JsonValue, params: Option<&JsonValue>) -> JsonValue {
        let Some(p) = params else {
            return jsonrpc_error(req_id, -32602, "missing params for tools/call");
        };
        let Some(name) = p.get("name").and_then(JsonValue::as_str) else {
            return jsonrpc_error(req_id, -32602, "missing tool 'name'");
        };
        let empty = JsonValue::Object(Vec::new());
        let args = p.get("arguments").unwrap_or(&empty);

        let outcome = match name {
            "eval" => self.tool_eval(args),
            "inspect" => self.tool_inspect(args),
            "tx" => self.tool_tx(args),
            "export" => self.tool_export(args),
            _ => {
                return jsonrpc_error(req_id, -32602, &format!("unknown tool: {name}"));
            }
        };

        match outcome {
            Ok(content) => jsonrpc_result(
                req_id,
                JsonValue::object(vec![("content", JsonValue::Array(content))]),
            ),
            Err(err) => jsonrpc_result(
                req_id,
                JsonValue::object(vec![
                    ("content", JsonValue::Array(vec![text_block(err)])),
                    ("isError", JsonValue::Bool(true)),
                ]),
            ),
        }
    }

    fn tool_eval(&mut self, args: &JsonValue) -> Result<Vec<JsonValue>, String> {
        let load = args.get("load").and_then(JsonValue::as_str);
        let code = args.get("code").and_then(JsonValue::as_str);
        let actions = args.get("actions").and_then(JsonValue::as_str);
        let strict = args
            .get("strict")
            .and_then(JsonValue::as_bool)
            .unwrap_or(true);
        let preview = args
            .get("preview")
            .and_then(JsonValue::as_bool)
            .unwrap_or(false);
        let audit = args
            .get("audit")
            .and_then(JsonValue::as_bool)
            .unwrap_or(false);
        let out_paths = parse_string_array(args.get("out"))?;

        if load.is_none() && code.is_none() && actions.is_none() {
            return Err("eval requires at least one of 'code', 'actions', or 'load'".to_string());
        }

        if let Some(src) = load {
            let doc = load_document(src, &self.policy)?;
            self.session = Session::new(doc);
        }

        let mut created: Vec<String> = Vec::new();
        let mut modified: Vec<String> = Vec::new();
        let mut deleted: Vec<String> = Vec::new();
        let mut assertions_passed: usize = 0;
        let mut warnings: Vec<String> = Vec::new();
        let mut queries: Vec<String> = Vec::new();
        let mut logs: Vec<String> = Vec::new();
        let mut exported: Vec<JsonValue> = Vec::new();

        if let Some(script) = code {
            let report = eval_script(&mut self.session, script, EvalOptions { strict })?;
            created.extend(report.created_ids);
            modified.extend(report.modified_ids);
            deleted.extend(report.deleted_ids);
            assertions_passed += report.assertions_passed;
            warnings.extend(report.warnings);
        }

        if let Some(act_str) = actions {
            let ids_before: HashSet<String> = self
                .session
                .document()
                .all_drawable_ids()
                .into_iter()
                .collect();
            let act_out = run_actions(&mut self.session, act_str)?;
            let ids_after: HashSet<String> = self
                .session
                .document()
                .all_drawable_ids()
                .into_iter()
                .collect();
            for id in &ids_after {
                if !ids_before.contains(id) && !created.contains(id) {
                    created.push(id.clone());
                }
            }
            for id in &ids_before {
                if !ids_after.contains(id) && !deleted.contains(id) {
                    deleted.push(id.clone());
                }
            }
            queries.extend(act_out.queries);
            logs.extend(act_out.logs);
            for req in act_out.exports {
                let bytes = execute_export(self.session.document(), &req, Some(&self.policy))?;
                if let Some(fname) = req.filename {
                    exported.push(JsonValue::object(vec![
                        ("path", JsonValue::from(fname)),
                        ("bytes", JsonValue::from(bytes.len())),
                    ]));
                }
            }
        }

        for path in out_paths {
            let req = ExportRequest {
                filename: Some(path.clone()),
                format: infer_export_format(&path, false, false),
                area: ActionExportArea::Page,
                dpi: 96.0,
                width: None,
                height: None,
                export_id: None,
                export_id_only: false,
                background: None,
                text_to_path: false,
            };
            let bytes = execute_export(self.session.document(), &req, Some(&self.policy))?;
            exported.push(JsonValue::object(vec![
                ("path", JsonValue::from(path)),
                ("bytes", JsonValue::from(bytes.len())),
            ]));
        }

        let doc = self.session.document();
        let lint_issues = doc.lint();

        // Compact delta summary — omit empty arrays and omit lint completely when clean!
        let mut fields: Vec<(String, JsonValue)> = vec![(
            "canvas".to_string(),
            JsonValue::Array(vec![
                JsonValue::from(round4(doc.width())),
                JsonValue::from(round4(doc.height())),
            ]),
        )];
        if !created.is_empty() {
            fields.push(("created".to_string(), str_vec_json(created)));
        }
        if !modified.is_empty() {
            fields.push(("modified".to_string(), str_vec_json(modified)));
        }
        if !deleted.is_empty() {
            fields.push(("deleted".to_string(), str_vec_json(deleted)));
        }
        if assertions_passed > 0 {
            fields.push((
                "assertions_passed".to_string(),
                JsonValue::from(assertions_passed),
            ));
        }
        if !warnings.is_empty() {
            fields.push(("warnings".to_string(), str_vec_json(warnings)));
        }
        if !queries.is_empty() {
            fields.push(("queries".to_string(), str_vec_json(queries)));
        }
        if !logs.is_empty() {
            fields.push(("logs".to_string(), str_vec_json(logs)));
        }
        if !exported.is_empty() {
            fields.push(("exported".to_string(), JsonValue::Array(exported)));
        }
        if !lint_issues.is_empty() {
            fields.push(("lint".to_string(), lint_issues_json(&lint_issues)));
        }

        let mut content = vec![text_block(JsonValue::Object(fields).to_json_string())];

        if preview {
            let png = execute_export(
                doc,
                &ExportRequest {
                    filename: None,
                    format: ExportFormat::Png,
                    area: ActionExportArea::Page,
                    dpi: 96.0,
                    width: None,
                    height: None,
                    export_id: None,
                    export_id_only: false,
                    background: None,
                    text_to_path: false,
                },
                None,
            )?;
            content.push(image_png_block(&png));
        }

        if audit {
            let png = export_audit(doc, 800)?;
            content.push(image_png_block(&png));
        }

        Ok(content)
    }

    fn tool_inspect(&self, args: &JsonValue) -> Result<Vec<JsonValue>, String> {
        let mode = args
            .get("mode")
            .and_then(JsonValue::as_str)
            .unwrap_or("summary");
        let id = args.get("id").and_then(JsonValue::as_str);
        let doc = self.session.document();

        if let Some(elem_id) = id {
            if mode == "summary" || mode == "query" {
                return Ok(vec![text_block(
                    inspect_element_json(doc, elem_id)?.to_json_string(),
                )]);
            }
        }

        let text = match mode {
            "summary" => {
                let vb = doc.view_box();
                let db = doc.drawing_bbox();
                let layers: Vec<JsonValue> = doc
                    .layers()
                    .into_iter()
                    .map(|(lid, label)| {
                        JsonValue::Array(vec![JsonValue::from(lid), JsonValue::from(label)])
                    })
                    .collect();
                let lint = doc.lint();
                let lint_errors = lint
                    .iter()
                    .filter(|i| i.severity == LintSeverity::Error)
                    .count();
                let lint_warnings = lint
                    .iter()
                    .filter(|i| i.severity == LintSeverity::Warning)
                    .count();
                let checkpoints: Vec<JsonValue> = self
                    .session
                    .checkpoints()
                    .keys()
                    .map(|k| JsonValue::from(k.as_str()))
                    .collect();
                let mut fields = vec![
                    (
                        "canvas".to_string(),
                        JsonValue::Array(vec![
                            JsonValue::from(round4(doc.width())),
                            JsonValue::from(round4(doc.height())),
                        ]),
                    ),
                    ("view_box".to_string(), rect_json(vb)),
                    ("drawing_bbox".to_string(), rect_json(db)),
                    (
                        "elements".to_string(),
                        JsonValue::from(doc.all_drawable_ids().len()),
                    ),
                    ("layers".to_string(), JsonValue::Array(layers)),
                    (
                        "undo_depth".to_string(),
                        JsonValue::from(self.session.undo_depth()),
                    ),
                    (
                        "redo_depth".to_string(),
                        JsonValue::from(self.session.redo_depth()),
                    ),
                ];
                if !self.session.selection().is_empty() {
                    fields.push((
                        "selection".to_string(),
                        str_vec_json(self.session.selection().to_vec()),
                    ));
                }
                if !checkpoints.is_empty() {
                    fields.push(("checkpoints".to_string(), JsonValue::Array(checkpoints)));
                }
                if lint_errors > 0 || lint_warnings > 0 {
                    fields.push(("lint_errors".to_string(), JsonValue::from(lint_errors)));
                    fields.push(("lint_warnings".to_string(), JsonValue::from(lint_warnings)));
                }
                JsonValue::Object(fields).to_json_string()
            }
            "query" => format_query_all(doc),
            "lint" => {
                let issues = doc.lint();
                JsonValue::object(vec![
                    ("clean", JsonValue::Bool(issues.is_empty())),
                    ("issues", lint_issues_json(&issues)),
                ])
                .to_json_string()
            }
            "layers" => {
                let items: Vec<JsonValue> = doc
                    .layers()
                    .into_iter()
                    .map(|(lid, label)| {
                        JsonValue::object(vec![
                            ("id", JsonValue::from(lid)),
                            ("label", JsonValue::from(label)),
                        ])
                    })
                    .collect();
                JsonValue::Array(items).to_json_string()
            }
            "svg" => {
                let fmt = match args
                    .get("format")
                    .and_then(JsonValue::as_str)
                    .unwrap_or("inkscape")
                {
                    "inkscape" => SvgFormat::Inkscape,
                    "plain" => SvgFormat::Plain,
                    "optimized" => SvgFormat::Optimized,
                    other => {
                        return Err(format!(
                            "invalid svg format '{other}' (expected 'inkscape', 'plain', or 'optimized')"
                        ));
                    }
                };
                doc.to_svg_string(fmt)
            }
            other => {
                return Err(format!(
                    "invalid inspect mode '{other}' (expected summary, query, lint, layers, or svg)"
                ));
            }
        };

        Ok(vec![text_block(text)])
    }

    fn tool_tx(&mut self, args: &JsonValue) -> Result<Vec<JsonValue>, String> {
        let op = args.get("op").and_then(JsonValue::as_str).ok_or_else(|| {
            "tx requires 'op' (load|checkpoint|rollback|undo|redo|reset)".to_string()
        })?;

        let result = match op {
            "load" => {
                let doc = if let Some(svg) = args.get("svg").and_then(JsonValue::as_str) {
                    Document::parse(svg)?
                } else if let Some(path) = args.get("path").and_then(JsonValue::as_str) {
                    load_document(path, &self.policy)?
                } else {
                    return Err("tx op='load' requires 'path' or 'svg'".to_string());
                };
                let w = round4(doc.width());
                let h = round4(doc.height());
                let elements = doc.all_drawable_ids().len();
                self.session = Session::new(doc);
                JsonValue::object(vec![
                    ("ok", JsonValue::Bool(true)),
                    ("op", JsonValue::from("load")),
                    (
                        "canvas",
                        JsonValue::Array(vec![JsonValue::from(w), JsonValue::from(h)]),
                    ),
                    ("elements", JsonValue::from(elements)),
                ])
            }
            "checkpoint" => {
                let name = args
                    .get("name")
                    .and_then(JsonValue::as_str)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| "tx op='checkpoint' requires 'name'".to_string())?;
                self.session.checkpoint(name);
                JsonValue::object(vec![
                    ("ok", JsonValue::Bool(true)),
                    ("op", JsonValue::from("checkpoint")),
                    ("name", JsonValue::from(name)),
                ])
            }
            "rollback" => {
                let name = args
                    .get("name")
                    .and_then(JsonValue::as_str)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| "tx op='rollback' requires 'name'".to_string())?;
                self.session.rollback(name)?;
                let doc = self.session.document();
                JsonValue::object(vec![
                    ("ok", JsonValue::Bool(true)),
                    ("op", JsonValue::from("rollback")),
                    ("name", JsonValue::from(name)),
                    (
                        "canvas",
                        JsonValue::Array(vec![
                            JsonValue::from(round4(doc.width())),
                            JsonValue::from(round4(doc.height())),
                        ]),
                    ),
                ])
            }
            "undo" => {
                let ok = self.session.undo();
                JsonValue::object(vec![
                    ("ok", JsonValue::Bool(ok)),
                    ("op", JsonValue::from("undo")),
                    ("undo_depth", JsonValue::from(self.session.undo_depth())),
                    ("redo_depth", JsonValue::from(self.session.redo_depth())),
                ])
            }
            "redo" => {
                let ok = self.session.redo();
                JsonValue::object(vec![
                    ("ok", JsonValue::Bool(ok)),
                    ("op", JsonValue::from("redo")),
                    ("undo_depth", JsonValue::from(self.session.undo_depth())),
                    ("redo_depth", JsonValue::from(self.session.redo_depth())),
                ])
            }
            "reset" => {
                let w = args
                    .get("width")
                    .and_then(JsonValue::as_f64)
                    .unwrap_or(800.0);
                let h = args
                    .get("height")
                    .and_then(JsonValue::as_f64)
                    .unwrap_or(600.0);
                if !w.is_finite() || !h.is_finite() || w <= 0.0 || h <= 0.0 {
                    return Err(
                        "tx op='reset' width and height must be positive numbers".to_string()
                    );
                }
                self.session.reset(w, h);
                JsonValue::object(vec![
                    ("ok", JsonValue::Bool(true)),
                    ("op", JsonValue::from("reset")),
                    (
                        "canvas",
                        JsonValue::Array(vec![
                            JsonValue::from(round4(w)),
                            JsonValue::from(round4(h)),
                        ]),
                    ),
                ])
            }
            other => {
                return Err(format!(
                    "invalid tx op '{other}' (expected load, checkpoint, rollback, undo, redo, or reset)"
                ));
            }
        };

        Ok(vec![text_block(result.to_json_string())])
    }

    fn tool_export(&self, args: &JsonValue) -> Result<Vec<JsonValue>, String> {
        let paths = parse_string_array(args.get("paths"))?;
        let plain = args
            .get("plain")
            .and_then(JsonValue::as_bool)
            .unwrap_or(false);
        let optimized = args
            .get("optimized")
            .and_then(JsonValue::as_bool)
            .unwrap_or(false);
        let area = match args.get("area").and_then(JsonValue::as_str) {
            None | Some("page") => ActionExportArea::Page,
            Some("drawing") => ActionExportArea::Drawing,
            Some(other) => {
                return Err(format!(
                    "invalid export area '{other}' (expected 'page' or 'drawing')"
                ));
            }
        };
        let dpi = args.get("dpi").and_then(JsonValue::as_f64).unwrap_or(96.0);
        let width = args.get("width").and_then(JsonValue::as_u32);
        let height = args.get("height").and_then(JsonValue::as_u32);
        let export_id = args
            .get("export_id")
            .and_then(JsonValue::as_str)
            .map(str::to_string);
        let id_only = args
            .get("id_only")
            .and_then(JsonValue::as_bool)
            .unwrap_or(false);
        let background = match args.get("background").and_then(JsonValue::as_str) {
            Some(raw) => {
                Some(Color::parse(raw).ok_or_else(|| format!("invalid background color '{raw}'"))?)
            }
            None => None,
        };
        let text_to_path = args
            .get("text_to_path")
            .and_then(JsonValue::as_bool)
            .unwrap_or(false);
        let audit_size = args.get("audit_size").and_then(JsonValue::as_u32);
        let inline_png = args
            .get("inline_png")
            .and_then(JsonValue::as_bool)
            .unwrap_or(false);

        if paths.is_empty() && !inline_png && audit_size.is_none() {
            return Err(
                "export requires at least one of 'paths', 'inline_png: true', or 'audit_size'"
                    .to_string(),
            );
        }

        let doc = self.session.document();
        let mut exported_entries = Vec::new();
        for path in paths {
            let req = ExportRequest {
                filename: Some(path.clone()),
                format: infer_export_format(&path, plain, optimized),
                area,
                dpi,
                width,
                height,
                export_id: export_id.clone(),
                export_id_only: id_only,
                background,
                text_to_path,
            };
            let bytes = execute_export(doc, &req, Some(&self.policy))?;
            exported_entries.push(JsonValue::object(vec![
                ("path", JsonValue::from(path)),
                ("bytes", JsonValue::from(bytes.len())),
            ]));
        }

        let mut content = Vec::new();
        let mut summary_fields = Vec::new();
        if !exported_entries.is_empty() {
            summary_fields.push(("exported".to_string(), JsonValue::Array(exported_entries)));
        }

        let mut images = Vec::new();
        if inline_png {
            let req = ExportRequest {
                filename: None,
                format: ExportFormat::Png,
                area,
                dpi,
                width,
                height,
                export_id,
                export_id_only: id_only,
                background,
                text_to_path,
            };
            let png = execute_export(doc, &req, None)?;
            summary_fields.push(("inline_png_bytes".to_string(), JsonValue::from(png.len())));
            images.push(image_png_block(&png));
        }

        if let Some(sz) = audit_size {
            let png = export_audit(doc, sz)?;
            summary_fields.push(("audit_png_bytes".to_string(), JsonValue::from(png.len())));
            images.push(image_png_block(&png));
        }

        content.push(text_block(
            JsonValue::Object(summary_fields).to_json_string(),
        ));
        content.extend(images);
        Ok(content)
    }
}

/// Runs the MCP server over `stdin`/`stdout` until EOF.
///
/// Supports standard newline-delimited JSON-RPC 2.0 frames as well as LSP-style
/// `Content-Length: N\r\n\r\n<body>` frames.
pub fn run_stdio(config: McpServerConfig) -> Result<(), String> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = stdin.lock();
    let mut writer = stdout.lock();
    let mut server = McpServer::new(config);
    run_io(&mut server, &mut reader, &mut writer)
}

/// Runs the MCP message loop against arbitrary [`BufRead`] and [`Write`] streams.
pub fn run_io<R: BufRead, W: Write>(
    server: &mut McpServer,
    reader: &mut R,
    writer: &mut W,
) -> Result<(), String> {
    let mut line = String::new();
    loop {
        line.clear();
        let n = reader
            .read_line(&mut line)
            .map_err(|e| format!("failed reading MCP input: {e}"))?;
        if n == 0 {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        // Handle optional LSP-style Content-Length framing gracefully.
        let (payload, use_content_length) =
            if let Some(rest) = strip_prefix_ascii_ci(trimmed, "content-length:") {
                let content_len: usize = rest
                    .trim()
                    .parse()
                    .map_err(|e| format!("invalid Content-Length header: {e}"))?;
                // Consume remaining header lines until empty line.
                loop {
                    line.clear();
                    let hn = reader
                        .read_line(&mut line)
                        .map_err(|e| format!("failed reading MCP header: {e}"))?;
                    if hn == 0 || line.trim().is_empty() {
                        break;
                    }
                }
                let mut buf = vec![0u8; content_len];
                reader
                    .read_exact(&mut buf)
                    .map_err(|e| format!("failed reading MCP body ({content_len} bytes): {e}"))?;
                let body = String::from_utf8(buf)
                    .map_err(|e| format!("invalid UTF-8 in MCP body: {e}"))?;
                (body, true)
            } else {
                (trimmed.to_string(), false)
            };

        if let Some(resp) = server.handle_message(&payload) {
            if use_content_length {
                write!(writer, "Content-Length: {}\r\n\r\n{resp}", resp.len())
                    .map_err(|e| format!("failed writing MCP response: {e}"))?;
            } else {
                writeln!(writer, "{resp}")
                    .map_err(|e| format!("failed writing MCP response: {e}"))?;
            }
            writer
                .flush()
                .map_err(|e| format!("failed flushing MCP output: {e}"))?;
        }
    }
    Ok(())
}

/// Returns the ultra-compact 4-tool MCP schema array (`eval`, `inspect`, `tx`, `export`).
pub fn tools_schema_json() -> JsonValue {
    JsonValue::Array(vec![
        tool_def(
            "eval",
            "Run inkless DSL or Inkscape actions on the active doc; optional load, export, preview/audit PNG.",
            vec![
                ("code", prop_type("string", "inkless DSL script")),
                ("actions", prop_type("string", "Inkscape --actions string")),
                ("strict", prop_type("boolean", "Rollback on assert fail (default true)")),
                ("load", prop_type("string", "SVG path, library:<id>, or inline <svg> to load first")),
                ("out", prop_str_array("Output file paths (.svg/.png/.pdf)")),
                ("audit", prop_type("boolean", "Attach 2x2 audit PNG")),
                ("preview", prop_type("boolean", "Attach preview PNG")),
            ],
            &[],
        ),
        tool_def(
            "inspect",
            "Inspect active doc: summary, query bboxes, lint, layers, or SVG.",
            vec![
                (
                    "mode",
                    prop_enum(
                        &["summary", "query", "lint", "layers", "svg"],
                        "Mode (default summary)",
                    ),
                ),
                ("id", prop_type("string", "Element ID detail")),
                (
                    "format",
                    prop_enum(&["inkscape", "plain", "optimized"], "SVG format for mode=svg"),
                ),
            ],
            &[],
        ),
        tool_def(
            "tx",
            "Transactional doc control: load, checkpoint, rollback, undo, redo, reset.",
            vec![
                (
                    "op",
                    prop_enum(
                        &["load", "checkpoint", "rollback", "undo", "redo", "reset"],
                        "Operation",
                    ),
                ),
                ("name", prop_type("string", "Checkpoint name")),
                ("path", prop_type("string", "SVG file path or library:<id>")),
                ("svg", prop_type("string", "Inline SVG string")),
                ("width", prop_type("number", "Reset width")),
                ("height", prop_type("number", "Reset height")),
            ],
            &["op"],
        ),
        tool_def(
            "export",
            "Export active doc to SVG/PNG/PDF files or inline PNG.",
            vec![
                ("paths", prop_str_array("Output paths (.svg/.png/.pdf)")),
                ("plain", prop_type("boolean", "Plain SVG")),
                ("optimized", prop_type("boolean", "Optimized SVG")),
                ("area", prop_enum(&["page", "drawing"], "Export area")),
                ("dpi", prop_type("number", "DPI (default 96)")),
                ("width", prop_type("integer", "Width px")),
                ("height", prop_type("integer", "Height px")),
                ("export_id", prop_type("string", "Element ID")),
                ("id_only", prop_type("boolean", "Hide other elements")),
                ("background", prop_type("string", "CSS color")),
                ("text_to_path", prop_type("boolean", "Outline text")),
                ("audit_size", prop_type("integer", "2x2 audit PNG size px")),
                ("inline_png", prop_type("boolean", "Return inline base64 PNG")),
            ],
            &[],
        ),
    ])
}

fn tool_def(
    name: &str,
    description: &str,
    properties: Vec<(&str, JsonValue)>,
    required: &[&str],
) -> JsonValue {
    let mut schema = vec![
        ("type".to_string(), JsonValue::from("object")),
        ("properties".to_string(), JsonValue::object(properties)),
    ];
    if !required.is_empty() {
        schema.push((
            "required".to_string(),
            JsonValue::Array(required.iter().map(|r| JsonValue::from(*r)).collect()),
        ));
    }
    JsonValue::object(vec![
        ("name", JsonValue::from(name)),
        ("description", JsonValue::from(description)),
        ("inputSchema", JsonValue::Object(schema)),
    ])
}

fn prop_type(ty: &str, desc: &str) -> JsonValue {
    JsonValue::object(vec![
        ("type", JsonValue::from(ty)),
        ("description", JsonValue::from(desc)),
    ])
}

fn prop_enum(variants: &[&str], desc: &str) -> JsonValue {
    JsonValue::object(vec![
        ("type", JsonValue::from("string")),
        (
            "enum",
            JsonValue::Array(variants.iter().map(|v| JsonValue::from(*v)).collect()),
        ),
        ("description", JsonValue::from(desc)),
    ])
}

fn prop_str_array(desc: &str) -> JsonValue {
    JsonValue::object(vec![
        ("type", JsonValue::from("array")),
        (
            "items",
            JsonValue::object(vec![("type", JsonValue::from("string"))]),
        ),
        ("description", JsonValue::from(desc)),
    ])
}

fn load_document(source: &str, policy: &PathPolicy) -> Result<Document, String> {
    if source.trim_start().starts_with('<') {
        Document::parse(source)
    } else if let Some(lib_id) = strip_library_prefix(source) {
        let (_, raw) = load_library_svg(lib_id)?;
        Document::parse(&raw)
    } else {
        let resolved = policy.resolve_read(source)?;
        let raw = fs::read_to_string(&resolved)
            .map_err(|e| format!("failed to read '{}': {e}", resolved.display()))?;
        Document::parse(&raw)
    }
}

fn inspect_element_json(doc: &Document, raw_id: &str) -> Result<JsonValue, String> {
    let clean = raw_id.trim().strip_prefix('#').unwrap_or(raw_id.trim());
    let elem = doc
        .find_by_id(clean)
        .ok_or_else(|| format!("element '#{clean}' not found"))?;
    let mut fields = vec![
        ("id".to_string(), JsonValue::from(clean)),
        ("tag".to_string(), JsonValue::from(elem.tag.as_str())),
    ];
    if let Some(geom) = doc.query_id(clean) {
        fields.push(("geom_bbox".to_string(), rect_json(geom.geom_bbox)));
        fields.push(("visual_bbox".to_string(), rect_json(geom.visual_bbox)));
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
    Ok(JsonValue::Object(fields))
}

fn parse_string_array(val: Option<&JsonValue>) -> Result<Vec<String>, String> {
    let Some(v) = val else {
        return Ok(Vec::new());
    };
    if v.is_null() {
        return Ok(Vec::new());
    }
    if let Some(s) = v.as_str() {
        return Ok(vec![s.to_string()]);
    }
    let arr = v
        .as_array()
        .ok_or_else(|| "expected an array of strings".to_string())?;
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let s = item
            .as_str()
            .ok_or_else(|| "array items must be strings".to_string())?;
        out.push(s.to_string());
    }
    Ok(out)
}

fn lint_issues_json(issues: &[LintIssue]) -> JsonValue {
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

fn str_vec_json(items: Vec<String>) -> JsonValue {
    JsonValue::Array(items.into_iter().map(JsonValue::String).collect())
}

fn text_block(text: String) -> JsonValue {
    JsonValue::object(vec![
        ("type", JsonValue::from("text")),
        ("text", JsonValue::String(text)),
    ])
}

fn image_png_block(png_bytes: &[u8]) -> JsonValue {
    JsonValue::object(vec![
        ("type", JsonValue::from("image")),
        ("data", JsonValue::String(base64_encode(png_bytes))),
        ("mimeType", JsonValue::from("image/png")),
    ])
}

fn jsonrpc_result(id: JsonValue, result: JsonValue) -> JsonValue {
    JsonValue::object(vec![
        ("jsonrpc", JsonValue::from("2.0")),
        ("id", id),
        ("result", result),
    ])
}

fn jsonrpc_error(id: JsonValue, code: i64, message: &str) -> JsonValue {
    JsonValue::object(vec![
        ("jsonrpc", JsonValue::from("2.0")),
        ("id", id),
        (
            "error",
            JsonValue::object(vec![
                ("code", JsonValue::from(code)),
                ("message", JsonValue::from(message)),
            ]),
        ),
    ])
}

fn strip_prefix_ascii_ci<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    if s.len() >= prefix.len() && s[..prefix.len()].eq_ignore_ascii_case(prefix) {
        Some(&s[prefix.len()..])
    } else {
        None
    }
}
