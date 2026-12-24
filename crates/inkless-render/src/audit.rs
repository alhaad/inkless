//! 2×2 Visual Diagnostic Audit Sheet generator (`Rendered` | `Wireframe` / `Bounds & IDs` | `Lint Heatmap`).

use inkless_font::TextAnchor;
use inkless_svg::{Color, Document, LintSeverity};

use crate::canvas::Pixmap;
use crate::png::encode_png;
use crate::raster::{
    compute_viewport, draw_bbox_overlays, draw_rect_outline_px, draw_text_pill, fill_rect_px,
    fill_solid_path, outlined_text_path, render_document, ExportArea, RenderOptions,
};

/// Renders a 2×2 visual audit sheet of `doc` at `size × size` pixels and encodes it as PNG.
///
/// Quadrants:
/// 1. Top-left: **Rendered** (full color + filters over subtle transparency checkerboard)
/// 2. Top-right: **Wireframe** (all vector paths stroked cleanly to expose overlaps/hidden shapes)
/// 3. Bottom-left: **Bounds & IDs** (faded render + colored bounding boxes and element ID labels)
/// 4. Bottom-right: **Lint Heatmap** (faded render + red/amber lint highlights + issue summary banner)
pub fn render_audit_png(doc: &Document, size: u32) -> Result<Vec<u8>, String> {
    let pm = render_audit_pixmap(doc, size)?;
    Ok(encode_png(&pm))
}

/// Renders a 2×2 visual audit sheet of `doc` into an RGBA8 [`Pixmap`] of size `size × size`.
pub fn render_audit_pixmap(doc: &Document, size: u32) -> Result<Pixmap, String> {
    let total = size.max(128);
    let left_w = total / 2;
    let right_w = total - left_w;
    let top_h = total / 2;
    let bot_h = total - top_h;

    let header_h = (top_h / 10).clamp(18, 28);

    // Pre-render the document once for left/bottom quadrants that reuse the color render.
    let q1_content_h = top_h.saturating_sub(header_h).max(1);
    let q2_content_h = top_h.saturating_sub(header_h).max(1);
    let q3_content_h = bot_h.saturating_sub(header_h).max(1);
    let q4_content_h = bot_h.saturating_sub(header_h).max(1);

    let color_opts_left = RenderOptions {
        width: Some(left_w),
        height: Some(q1_content_h),
        area: ExportArea::Page,
        background: None,
        ..Default::default()
    };
    let rendered_left = render_document(doc, &color_opts_left)?;

    // Quadrant 1 (Top-Left): Rendered over light checkerboard
    let mut q1 = Pixmap::new(left_w, top_h);
    draw_checkerboard(&mut q1, 0, header_h, left_w, q1_content_h, 8);
    q1.composite_at(&rendered_left, 0, header_h as i32, 1.0, None);
    draw_quadrant_header(&mut q1, header_h, "1. RENDERED", Color::rgb(30, 41, 59));

    // Quadrant 2 (Top-Right): Wireframe
    let wire_opts = RenderOptions {
        width: Some(right_w),
        height: Some(q2_content_h),
        area: ExportArea::Page,
        background: Some(Color::WHITE),
        wireframe: true,
        ..Default::default()
    };
    let rendered_wire = render_document(doc, &wire_opts)?;
    let mut q2 = Pixmap::new(right_w, top_h);
    q2.fill(Color::WHITE);
    q2.blit_at(&rendered_wire, 0, header_h);
    draw_quadrant_header(&mut q2, header_h, "2. WIREFRAME", Color::rgb(30, 58, 138));

    // Quadrant 3 (Bottom-Left): Bounds & IDs (faded render + colored bboxes + ID tags)
    let q3_opts = RenderOptions {
        width: Some(left_w),
        height: Some(q3_content_h),
        area: ExportArea::Page,
        background: None,
        ..Default::default()
    };
    let rendered_q3 = if q3_content_h == q1_content_h {
        rendered_left.clone()
    } else {
        render_document(doc, &q3_opts)?
    };
    let mut q3_content = Pixmap::new(left_w, q3_content_h);
    q3_content.fill(Color::WHITE);
    q3_content.composite_over(&rendered_q3, 0.35);
    let vp_q3 = compute_viewport(doc, &q3_opts)?;
    draw_bbox_overlays(doc, &vp_q3, &mut q3_content);

    let mut q3 = Pixmap::new(left_w, bot_h);
    q3.fill(Color::WHITE);
    q3.blit_at(&q3_content, 0, header_h);
    draw_quadrant_header(&mut q3, header_h, "3. BOUNDS & IDS", Color::rgb(17, 94, 89));

    // Quadrant 4 (Bottom-Right): Lint Heatmap
    let q4_opts = RenderOptions {
        width: Some(right_w),
        height: Some(q4_content_h),
        area: ExportArea::Page,
        background: None,
        ..Default::default()
    };
    let rendered_q4 = if right_w == left_w && q4_content_h == q1_content_h {
        rendered_left
    } else {
        render_document(doc, &q4_opts)?
    };
    let mut q4_content = Pixmap::new(right_w, q4_content_h);
    q4_content.fill(Color::WHITE);
    q4_content.composite_over(&rendered_q4, 0.30);

    let vp_q4 = compute_viewport(doc, &q4_opts)?;
    let issues = doc.lint();
    let queried = doc.query_all();

    let mut err_count = 0usize;
    let mut warn_count = 0usize;
    let mut info_count = 0usize;

    for issue in &issues {
        match issue.severity {
            LintSeverity::Error => err_count += 1,
            LintSeverity::Warning => warn_count += 1,
            LintSeverity::Info => info_count += 1,
        }

        let (fill_col, border_col) = match issue.severity {
            LintSeverity::Error => (Color::rgba(220, 38, 38, 80), Color::rgb(220, 38, 38)),
            LintSeverity::Warning => (Color::rgba(217, 119, 6, 80), Color::rgb(217, 119, 6)),
            LintSeverity::Info => (Color::rgba(37, 99, 235, 65), Color::rgb(37, 99, 235)),
        };

        if let Some(ref target_id) = issue.element_id {
            if let Some(geom) = queried.iter().find(|g| &g.id == target_id) {
                let b = if !geom.visual_bbox.is_empty() {
                    geom.visual_bbox
                } else {
                    geom.geom_bbox
                };
                if !b.is_empty() {
                    let px_r = b.transform(vp_q4.transform);
                    let x = px_r.min_x.floor() as i32;
                    let y = px_r.min_y.floor() as i32;
                    let w = (px_r.max_x.ceil() as i32 - x).max(2);
                    let h = (px_r.max_y.ceil() as i32 - y).max(2);
                    fill_rect_px(x, y, w, h, fill_col, &mut q4_content);
                    draw_rect_outline_px(px_r, 2, border_col, &mut q4_content);
                    draw_text_pill(
                        &issue.code,
                        px_r.min_x.max(2.0),
                        (px_r.min_y - 12.0).max(2.0),
                        8.0,
                        Color::rgba(border_col.r, border_col.g, border_col.b, 230),
                        Color::WHITE,
                        &mut q4_content,
                    );
                }
            }
        }
    }

    // Summary count banner at bottom of Quadrant 4
    let (banner_text, banner_bg) = if err_count == 0 && warn_count == 0 && info_count == 0 {
        (
            "LINT PASS: 0 ERRORS, 0 WARNINGS".to_string(),
            Color::rgba(21, 128, 61, 235),
        )
    } else if err_count > 0 {
        (
            format!("{err_count} ERR | {warn_count} WARN | {info_count} INFO"),
            Color::rgba(185, 28, 28, 235),
        )
    } else {
        (
            format!("{err_count} ERR | {warn_count} WARN | {info_count} INFO"),
            Color::rgba(180, 83, 9, 235),
        )
    };
    let banner_y = (q4_content_h as f64 - 18.0).max(2.0);
    draw_text_pill(
        &banner_text,
        6.0,
        banner_y,
        8.5,
        banner_bg,
        Color::WHITE,
        &mut q4_content,
    );

    let mut q4 = Pixmap::new(right_w, bot_h);
    q4.fill(Color::WHITE);
    q4.blit_at(&q4_content, 0, header_h);
    draw_quadrant_header(
        &mut q4,
        header_h,
        "4. LINT HEATMAP",
        Color::rgb(127, 29, 29),
    );

    // Assemble final 2×2 sheet with crisp dividers
    let mut sheet = Pixmap::new(total, total);
    sheet.blit_at(&q1, 0, 0);
    sheet.blit_at(&q2, left_w, 0);
    sheet.blit_at(&q3, 0, top_h);
    sheet.blit_at(&q4, left_w, top_h);

    let divider = Color::rgb(51, 65, 85);
    fill_rect_px((left_w as i32) - 1, 0, 2, total as i32, divider, &mut sheet);
    fill_rect_px(0, (top_h as i32) - 1, total as i32, 2, divider, &mut sheet);

    Ok(sheet)
}

fn draw_checkerboard(target: &mut Pixmap, x0: u32, y0: u32, w: u32, h: u32, cell: u32) {
    let light = Color::rgb(248, 250, 252);
    let dark = Color::rgb(226, 232, 240);
    let cell = cell.max(1);
    for dy in 0..h {
        let cy = dy / cell;
        for dx in 0..w {
            let cx = dx / cell;
            let col = if (cx + cy) & 1 == 0 { light } else { dark };
            target.set_pixel(x0 + dx, y0 + dy, col);
        }
    }
}

fn draw_quadrant_header(target: &mut Pixmap, header_h: u32, title: &str, bg: Color) {
    fill_rect_px(0, 0, target.width as i32, header_h as i32, bg, target);
    let font_size = ((header_h as f64) * 0.52).clamp(8.0, 14.0);
    let metrics = inkless_font::measure_text(title, font_size, 0.0, 0.0, TextAnchor::Start, 0.0);
    let baseline_y = ((header_h as f64) + metrics.ascent - metrics.descent) * 0.5;
    let path = outlined_text_path(
        title,
        font_size,
        8.0,
        baseline_y,
        TextAnchor::Start,
        true,
        false,
        0.3,
    );
    fill_solid_path(&path, Color::WHITE, target);
}
