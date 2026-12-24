//! Drop-in headless Inkscape CLI flag parser and execution engine.

use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use inkless_actions::{
    element_visual_bbox, fmt_coord, format_query_all, run_actions, ActionExportArea, ExportFormat,
    ExportRequest, Session,
};
use inkless_geom::Rect;
use inkless_mcp::{execute_export, infer_export_format};
use inkless_svg::{Color, Document};

use crate::spec::{HELP_TEXT, VERSION_TEXT};

/// Parsed Inkscape-compatible headless CLI options.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InkscapeArgs {
    pub input: Option<String>,
    pub pipe: bool,
    pub export_filename: Option<String>,
    pub export_types: Vec<ExportFormat>,
    pub export_plain_svg: bool,
    pub export_optimized_svg: bool,
    pub export_area: ActionExportArea,
    pub export_id: Option<String>,
    pub export_id_only: bool,
    pub export_dpi: f64,
    pub export_width: Option<u32>,
    pub export_height: Option<u32>,
    pub export_background: Option<Color>,
    pub export_background_opacity: Option<f64>,
    pub export_text_to_path: bool,
    pub actions: Option<String>,
    pub batch_process: bool,
    pub query_all: bool,
    pub query_id: Option<String>,
    pub query_fields: Vec<QueryField>,
    pub show_version: bool,
    pub show_help: bool,
}

/// Scalar geometry query requested via `-X`, `-Y`, `-W`, or `-H`.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum QueryField {
    X,
    Y,
    Width,
    Height,
}

/// Parses drop-in headless Inkscape CLI arguments (supporting both `--flag=val` and `--flag val`).
pub fn parse_inkscape_args(args: &[String]) -> Result<InkscapeArgs, String> {
    let mut opts = InkscapeArgs {
        export_dpi: 96.0,
        ..Default::default()
    };

    if args.is_empty() {
        opts.show_help = true;
        return Ok(opts);
    }

    // Bare `-h` or `--help` prints usage; `-h <N>` with other flags is `--export-height=<N>`.
    if args.len() == 1 && (args[0] == "-h" || args[0] == "--help") {
        opts.show_help = true;
        return Ok(opts);
    }

    let mut i = 0usize;
    while i < args.len() {
        let arg = args[i].as_str();

        if arg == "--" {
            i += 1;
            if i < args.len() && opts.input.is_none() {
                opts.input = Some(args[i].clone());
            }
            break;
        }

        // Split `--flag=value` if present.
        let (flag, inline_val) = if arg.starts_with("--") {
            match arg.split_once('=') {
                Some((f, v)) => (f, Some(v)),
                None => (arg, None),
            }
        } else {
            (arg, None)
        };

        let mut take_val = |name: &str| -> Result<String, String> {
            if let Some(v) = inline_val {
                Ok(v.to_string())
            } else if i + 1 < args.len() {
                i += 1;
                Ok(args[i].clone())
            } else {
                Err(format!("missing value for {name}"))
            }
        };

        match flag {
            "--help" => {
                opts.show_help = true;
                return Ok(opts);
            }
            "-V" | "--version" => {
                opts.show_version = true;
                return Ok(opts);
            }
            "--pipe" | "-p" => {
                opts.pipe = true;
            }
            "-o" | "--export-filename" => {
                opts.export_filename = Some(take_val(flag)?);
            }
            "--export-type" => {
                let raw = take_val(flag)?;
                for part in raw.split(',') {
                    let t = part.trim().to_ascii_lowercase();
                    if t.is_empty() {
                        continue;
                    }
                    let fmt = match t.as_str() {
                        "svg" => ExportFormat::Svg,
                        "plain-svg" | "plainsvg" => ExportFormat::PlainSvg,
                        "optimized-svg" | "optimizedsvg" => ExportFormat::OptimizedSvg,
                        "png" => ExportFormat::Png,
                        "pdf" => ExportFormat::Pdf,
                        other => {
                            return Err(format!(
                                "unsupported --export-type '{other}' (expected svg, png, or pdf)"
                            ));
                        }
                    };
                    opts.export_types.push(fmt);
                }
            }
            "--export-plain-svg" => {
                opts.export_plain_svg = true;
            }
            "--export-optimized-svg" => {
                opts.export_optimized_svg = true;
            }
            "--export-area-page" | "-C" => {
                opts.export_area = ActionExportArea::Page;
            }
            "--export-area-drawing" | "-D" => {
                opts.export_area = ActionExportArea::Drawing;
            }
            "--export-area" | "-a" => {
                let raw = take_val(flag)?;
                opts.export_area = ActionExportArea::Custom(parse_export_area(&raw)?);
            }
            "--export-id" | "-i" => {
                opts.export_id = Some(take_val(flag)?);
            }
            "--export-id-only" | "-j" => {
                opts.export_id_only = true;
            }
            "--export-dpi" | "-d" => {
                let raw = take_val(flag)?;
                let dpi: f64 = raw
                    .parse()
                    .map_err(|_| format!("invalid --export-dpi value '{raw}'"))?;
                if !dpi.is_finite() || dpi <= 0.0 {
                    return Err("--export-dpi must be a positive number".to_string());
                }
                opts.export_dpi = dpi;
            }
            "--export-width" | "-w" => {
                let raw = take_val(flag)?;
                let w: u32 = raw
                    .parse()
                    .map_err(|_| format!("invalid --export-width value '{raw}'"))?;
                if w == 0 {
                    return Err("--export-width must be > 0".to_string());
                }
                opts.export_width = Some(w);
            }
            "--export-height" | "-h" => {
                let raw = take_val(flag)?;
                let h: u32 = raw
                    .parse()
                    .map_err(|_| format!("invalid --export-height value '{raw}'"))?;
                if h == 0 {
                    return Err("--export-height must be > 0".to_string());
                }
                opts.export_height = Some(h);
            }
            "--export-background" | "-b" => {
                let raw = take_val(flag)?;
                let color = Color::parse(&raw)
                    .ok_or_else(|| format!("invalid --export-background color '{raw}'"))?;
                opts.export_background = Some(color);
            }
            "--export-background-opacity" | "-y" => {
                let raw = take_val(flag)?;
                let v: f64 = raw
                    .parse()
                    .map_err(|_| format!("invalid --export-background-opacity value '{raw}'"))?;
                if !v.is_finite() || v < 0.0 {
                    return Err("--export-background-opacity must be >= 0".to_string());
                }
                // Inkscape accepts either 0.0..=1.0 or 0..=255.
                let norm = if v > 1.0 && v <= 255.0 {
                    v / 255.0
                } else {
                    v.clamp(0.0, 1.0)
                };
                opts.export_background_opacity = Some(norm);
            }
            "--export-text-to-path" | "-T" => {
                opts.export_text_to_path = true;
            }
            "--actions" => {
                opts.actions = Some(take_val(flag)?);
            }
            "--batch-process" => {
                opts.batch_process = true;
            }
            "--query-all" | "-S" => {
                opts.query_all = true;
            }
            "--query-id" | "-I" => {
                opts.query_id = Some(take_val(flag)?);
            }
            "-X" | "--query-x" => opts.query_fields.push(QueryField::X),
            "-Y" | "--query-y" => opts.query_fields.push(QueryField::Y),
            "-W" | "--query-width" => opts.query_fields.push(QueryField::Width),
            "-H" | "--query-height" => opts.query_fields.push(QueryField::Height),
            "-" => {
                opts.pipe = true;
                opts.input = Some("-".to_string());
            }
            other if other.starts_with('-') => {
                return Err(format!("unrecognized option '{other}'"));
            }
            positional => {
                if opts.input.is_none() {
                    opts.input = Some(positional.to_string());
                } else {
                    return Err(format!(
                        "unexpected extra positional argument '{positional}'"
                    ));
                }
            }
        }
        i += 1;
    }

    Ok(opts)
}

/// Executes drop-in headless Inkscape mode and returns the process exit code.
pub fn run_inkscape_mode(
    args: &[String],
    stdin_bytes: Option<&[u8]>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let opts = match parse_inkscape_args(args) {
        Ok(o) => o,
        Err(e) => {
            let _ = writeln!(err, "error: {e}");
            return 1;
        }
    };

    if opts.show_help {
        let _ = writeln!(out, "{HELP_TEXT}");
        return 0;
    }
    if opts.show_version {
        let _ = writeln!(out, "{VERSION_TEXT}");
        return 0;
    }

    match execute_inkscape(opts, stdin_bytes, out) {
        Ok(()) => 0,
        Err(e) => {
            let _ = writeln!(err, "error: {e}");
            1
        }
    }
}

fn execute_inkscape(
    opts: InkscapeArgs,
    stdin_bytes: Option<&[u8]>,
    out: &mut dyn Write,
) -> Result<(), String> {
    let svg_raw = read_input_svg(opts.input.as_deref(), opts.pipe, stdin_bytes)?;
    let doc = Document::parse(&svg_raw)?;
    let mut session = Session::new(doc);

    let effective_bg = resolve_background(opts.export_background, opts.export_background_opacity);

    // Seed session export_config so `export-do` inside `--actions` inherits CLI flags.
    {
        let cfg = session.export_config_mut();
        cfg.filename = opts.export_filename.clone();
        cfg.plain_svg = opts.export_plain_svg;
        cfg.optimized_svg = opts.export_optimized_svg;
        cfg.dpi = opts.export_dpi;
        cfg.width = opts.export_width;
        cfg.height = opts.export_height;
        cfg.export_id = opts.export_id.clone();
        cfg.export_id_only = opts.export_id_only;
        cfg.background = effective_bg;
        cfg.text_to_path = opts.export_text_to_path;
        match opts.export_area {
            ActionExportArea::Page => {
                cfg.area_page = true;
                cfg.area_drawing = false;
                cfg.custom_area = None;
            }
            ActionExportArea::Drawing => {
                cfg.area_page = false;
                cfg.area_drawing = true;
                cfg.custom_area = None;
            }
            ActionExportArea::Custom(r) => {
                cfg.custom_area = Some(r);
            }
        }
        if opts.export_types.len() == 1 {
            cfg.export_type = opts.export_types[0];
        }
    }

    let mut action_exported = false;
    if let Some(ref actions_str) = opts.actions {
        let act_out = run_actions(&mut session, actions_str)?;
        for q in &act_out.queries {
            writeln!(out, "{q}").map_err(|e| format!("stdout write error: {e}"))?;
        }
        for req in &act_out.exports {
            action_exported = true;
            let bytes = execute_export(session.document(), req, None)?;
            if req.filename.as_deref() == Some("-") {
                out.write_all(&bytes)
                    .map_err(|e| format!("stdout write error: {e}"))?;
            }
        }
    }

    let doc = session.document();

    // Geometry queries (`--query-all`, `-X`, `-Y`, `-W`, `-H`).
    if opts.query_all {
        let csv = format_query_all(doc);
        if !csv.is_empty() {
            writeln!(out, "{csv}").map_err(|e| format!("stdout write error: {e}"))?;
        }
    }

    if !opts.query_fields.is_empty() {
        let rect = if let Some(ref qid) = opts.query_id {
            element_visual_bbox(doc, qid)
                .ok_or_else(|| format!("query-id '{qid}' not found or has empty bounding box"))?
        } else {
            let db = doc.drawing_bbox();
            if db.is_empty() {
                doc.view_box()
            } else {
                db
            }
        };
        for field in &opts.query_fields {
            let val = match field {
                QueryField::X => rect.min_x,
                QueryField::Y => rect.min_y,
                QueryField::Width => rect.width(),
                QueryField::Height => rect.height(),
            };
            writeln!(out, "{}", fmt_coord(val, 6))
                .map_err(|e| format!("stdout write error: {e}"))?;
        }
    }

    // CLI exports (unless `--actions` already performed `export-do`).
    let should_export = !action_exported
        && (opts.export_filename.is_some()
            || !opts.export_types.is_empty()
            || opts.export_plain_svg
            || opts.export_optimized_svg);

    if should_export {
        let requests = build_export_requests(&opts, effective_bg);
        for req in requests {
            let bytes = execute_export(doc, &req, None)?;
            if req.filename.is_none() || req.filename.as_deref() == Some("-") {
                out.write_all(&bytes)
                    .map_err(|e| format!("stdout write error: {e}"))?;
            }
        }
    }

    Ok(())
}

fn build_export_requests(opts: &InkscapeArgs, bg: Option<Color>) -> Vec<ExportRequest> {
    let apply_svg_variant = |fmt: ExportFormat| -> ExportFormat {
        if fmt == ExportFormat::Svg {
            if opts.export_optimized_svg {
                ExportFormat::OptimizedSvg
            } else if opts.export_plain_svg {
                ExportFormat::PlainSvg
            } else {
                ExportFormat::Svg
            }
        } else {
            fmt
        }
    };

    let make_req = |filename: Option<String>, format: ExportFormat| ExportRequest {
        filename,
        format: apply_svg_variant(format),
        area: opts.export_area,
        dpi: opts.export_dpi,
        width: opts.export_width,
        height: opts.export_height,
        export_id: opts.export_id.clone(),
        export_id_only: opts.export_id_only,
        background: bg,
        text_to_path: opts.export_text_to_path,
    };

    if !opts.export_types.is_empty() {
        if opts.export_types.len() == 1 {
            let fmt = apply_svg_variant(opts.export_types[0]);
            let fname = match opts.export_filename.as_deref() {
                Some(f) => Some(f.to_string()),
                None if opts.pipe || opts.input.as_deref() == Some("-") => Some("-".to_string()),
                None => Some(derive_output_path(opts.input.as_deref(), fmt)),
            };
            return vec![make_req(fname, fmt)];
        }

        // Multiple comma-separated export types (e.g. `--export-type=png,pdf`).
        let base_hint = opts
            .export_filename
            .as_deref()
            .filter(|f| *f != "-")
            .or(opts.input.as_deref());
        return opts
            .export_types
            .iter()
            .map(|&raw_fmt| {
                let fmt = apply_svg_variant(raw_fmt);
                let path = derive_output_path(base_hint, fmt);
                make_req(Some(path), fmt)
            })
            .collect();
    }

    // No explicit `--export-type`: use `-o` or `--export-plain-svg`/`--export-optimized-svg`.
    match opts.export_filename.as_deref() {
        Some(f) => {
            let fmt = infer_export_format(f, opts.export_plain_svg, opts.export_optimized_svg);
            vec![make_req(Some(f.to_string()), fmt)]
        }
        None => {
            let fmt = if opts.export_optimized_svg {
                ExportFormat::OptimizedSvg
            } else if opts.export_plain_svg {
                ExportFormat::PlainSvg
            } else {
                ExportFormat::Svg
            };
            let fname = if opts.pipe || opts.input.as_deref() == Some("-") {
                Some("-".to_string())
            } else {
                Some(derive_output_path(opts.input.as_deref(), fmt))
            };
            vec![make_req(fname, fmt)]
        }
    }
}

fn derive_output_path(hint: Option<&str>, format: ExportFormat) -> String {
    let ext = match format {
        ExportFormat::Png => "png",
        ExportFormat::Pdf => "pdf",
        ExportFormat::Svg | ExportFormat::PlainSvg | ExportFormat::OptimizedSvg => "svg",
    };

    let Some(raw) = hint.filter(|s| !s.is_empty() && *s != "-") else {
        return format!("out.{ext}");
    };
    let p = Path::new(raw);
    let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("out");
    let mut target: PathBuf = match p.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
        _ => PathBuf::new(),
    };
    let filename = if matches!(
        format,
        ExportFormat::Svg | ExportFormat::PlainSvg | ExportFormat::OptimizedSvg
    ) && raw.to_ascii_lowercase().ends_with(".svg")
    {
        format!("{stem}_out.{ext}")
    } else {
        format!("{stem}.{ext}")
    };
    target.push(filename);
    target.to_string_lossy().into_owned()
}

fn resolve_background(color: Option<Color>, opacity: Option<f64>) -> Option<Color> {
    match (color, opacity) {
        (Some(c), Some(op)) => Some(c.with_opacity(op)),
        (Some(c), None) => Some(c),
        (None, Some(op)) => Some(Color::WHITE.with_opacity(op)),
        (None, None) => None,
    }
}

fn parse_export_area(raw: &str) -> Result<Rect, String> {
    let parts: Vec<&str> = raw.split(':').collect();
    if parts.len() != 4 {
        return Err(format!(
            "invalid --export-area '{raw}' (expected x0:y0:x1:y1)"
        ));
    }
    let vals: Vec<f64> = parts
        .iter()
        .map(|s| {
            s.trim()
                .parse::<f64>()
                .map_err(|_| format!("invalid coordinate '{s}' in --export-area"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let min_x = vals[0].min(vals[2]);
    let min_y = vals[1].min(vals[3]);
    let max_x = vals[0].max(vals[2]);
    let max_y = vals[1].max(vals[3]);
    if (max_x - min_x) <= 0.0 || (max_y - min_y) <= 0.0 {
        return Err("--export-area must have positive width and height".to_string());
    }
    Ok(Rect::new(min_x, min_y, max_x, max_y))
}

pub(crate) fn read_input_svg(
    input: Option<&str>,
    pipe: bool,
    stdin_bytes: Option<&[u8]>,
) -> Result<String, String> {
    let use_stdin = pipe || input == Some("-");
    if use_stdin {
        if let Some(bytes) = stdin_bytes {
            return String::from_utf8(bytes.to_vec())
                .map_err(|e| format!("invalid UTF-8 on stdin: {e}"));
        }
        let mut buf = String::new();
        io::stdin()
            .read_to_string(&mut buf)
            .map_err(|e| format!("failed to read SVG from stdin: {e}"))?;
        return Ok(buf);
    }

    let path = input.ok_or_else(|| {
        "missing input SVG file (pass <file.svg>, library:<id>, or - / --pipe)".to_string()
    })?;
    let resolved = inkless_actions::resolve_input_path(path)?;
    fs::read_to_string(&resolved).map_err(|e| format!("failed to read '{path}': {e}"))
}
