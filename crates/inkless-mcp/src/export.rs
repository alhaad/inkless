//! Shared SVG/PNG/PDF/audit export executor for `inkless-mcp` and `inkless-cli`.

use std::borrow::Cow;
use std::fs;
use std::path::PathBuf;

use inkless_actions::{convert_all_text_to_paths, ActionExportArea, ExportFormat, ExportRequest};
use inkless_render::{render_audit_png, render_pdf, render_png, ExportArea, RenderOptions};
use inkless_svg::{Document, SvgFormat};

use crate::sandbox::PathPolicy;

/// Infers an [`ExportFormat`] from an output file extension and SVG mode flags.
pub fn infer_export_format(path: &str, plain: bool, optimized: bool) -> ExportFormat {
    let lower = path.trim().to_ascii_lowercase();
    if lower.ends_with(".png") {
        ExportFormat::Png
    } else if lower.ends_with(".pdf") {
        ExportFormat::Pdf
    } else if optimized {
        ExportFormat::OptimizedSvg
    } else if plain {
        ExportFormat::PlainSvg
    } else {
        ExportFormat::Svg
    }
}

/// Executes an [`ExportRequest`] against `doc`, optionally enforcing `root_policy` and writing
/// the output file when `req.filename` is set (and not `"-"`).
///
/// When `req.text_to_path` is `true`, text outlining runs on a cloned document so the caller's
/// live [`Document`] keeps its editable `<text>` elements intact.
pub fn execute_export(
    doc: &Document,
    req: &ExportRequest,
    root_policy: Option<&PathPolicy>,
) -> Result<Vec<u8>, String> {
    let write_path: Option<PathBuf> = match req.filename.as_deref() {
        Some(f) if !f.is_empty() && f != "-" => {
            if let Some(policy) = root_policy {
                Some(policy.resolve_write(f)?)
            } else {
                Some(PathBuf::from(f))
            }
        }
        _ => None,
    };

    let target_doc: Cow<'_, Document> = if req.text_to_path {
        let mut cloned = doc.clone();
        convert_all_text_to_paths(&mut cloned);
        Cow::Owned(cloned)
    } else {
        Cow::Borrowed(doc)
    };

    let bytes = match req.format {
        ExportFormat::Svg | ExportFormat::PlainSvg | ExportFormat::OptimizedSvg => {
            let fmt = match req.format {
                ExportFormat::Svg => SvgFormat::Inkscape,
                ExportFormat::PlainSvg => SvgFormat::Plain,
                ExportFormat::OptimizedSvg => SvgFormat::Optimized,
                _ => unreachable!(),
            };
            match req.area {
                ActionExportArea::Page => target_doc.to_svg_string(fmt).into_bytes(),
                ActionExportArea::Drawing => {
                    let bb = target_doc.drawing_bbox();
                    if bb.is_empty() {
                        target_doc.to_svg_string(fmt).into_bytes()
                    } else {
                        let mut fitted = target_doc.into_owned();
                        fitted.set_canvas(bb.width(), bb.height(), bb);
                        fitted.to_svg_string(fmt).into_bytes()
                    }
                }
                ActionExportArea::Custom(r) => {
                    let mut fitted = target_doc.into_owned();
                    fitted.set_canvas(r.width(), r.height(), r);
                    fitted.to_svg_string(fmt).into_bytes()
                }
            }
        }
        ExportFormat::Png => {
            let opts = render_options_from_request(req);
            render_png(&target_doc, &opts)?
        }
        ExportFormat::Pdf => {
            let opts = render_options_from_request(req);
            render_pdf(&target_doc, &opts)?
        }
    };

    if let Some(path) = write_path {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|e| {
                    format!(
                        "failed to create parent directory '{}': {e}",
                        parent.display()
                    )
                })?;
            }
        }
        fs::write(&path, &bytes)
            .map_err(|e| format!("failed to write '{}': {e}", path.display()))?;
    }

    Ok(bytes)
}

/// Renders a 2×2 visual audit PNG sheet (`Render` / `Wireframe` / `BBox` / `Lint`) at `size` px.
pub fn export_audit(doc: &Document, size: u32) -> Result<Vec<u8>, String> {
    let effective = if size == 0 { 800 } else { size };
    render_audit_png(doc, effective)
}

fn render_options_from_request(req: &ExportRequest) -> RenderOptions {
    let area = match req.area {
        ActionExportArea::Page => ExportArea::Page,
        ActionExportArea::Drawing => ExportArea::Drawing,
        ActionExportArea::Custom(r) => ExportArea::Custom(r),
    };
    RenderOptions {
        width: req.width,
        height: req.height,
        dpi: req.dpi,
        area,
        export_id: req.export_id.clone(),
        export_id_only: req.export_id_only,
        background: req.background,
        wireframe: false,
        draw_bboxes: false,
    }
}
