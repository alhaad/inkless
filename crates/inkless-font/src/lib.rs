//! Zero-dependency built-in geometric sans-serif vector font and text-to-path engine for `inkless`.
//!
//! Provides deterministic text measurement, stroke layout (including bold, italic,
//! multi-line, anchoring, and letter spacing), and stroke-to-filled-outline expansion
//! for SVG `--export-text-to-path` (`object-to-path` on `<text>` elements) with zero
//! external dependencies.

mod glyphs;
mod outline;

use glyphs::{glyph_advance_family, glyph_for_char_family, ASCENDER, DESCENDER, LINE_HEIGHT};
use outline::{expand_stroke_to_polygons, polygons_to_svg_path_d};

/// Regular stroke thickness as a fraction of `font_size` (geometric sans-serif).
const REGULAR_STROKE_FACTOR: f64 = 0.078;
/// Bold stroke thickness as a fraction of `font_size` (geometric sans-serif).
const BOLD_STROKE_FACTOR: f64 = 0.115;
/// Regular stroke thickness as a fraction of `font_size` (academic/LaTeX serif).
const SERIF_REGULAR_STROKE_FACTOR: f64 = 0.056;
/// Bold stroke thickness as a fraction of `font_size` (academic/LaTeX serif).
const SERIF_BOLD_STROKE_FACTOR: f64 = 0.092;
/// Horizontal shear angle for italic text (-12 deg in SVG Y-down, i.e. tops slant right).
const ITALIC_DEGREES: f64 = 12.0;

/// Built-in vector font family for `inkless`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FontFamily {
    /// Clean geometric sans-serif (default).
    #[default]
    Sans,
    /// Computer Modern / academic book serif with crisp cap & foot serifs.
    Serif,
}

/// SVG-compatible horizontal text anchoring relative to the origin `x`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextAnchor {
    /// Text starts at `x` and extends rightward.
    Start,
    /// Text is horizontally centered around `x`.
    Middle,
    /// Text ends at `x` and extends leftward.
    End,
}

/// Axis-aligned text bounding box and typographic metrics in SVG Y-down coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextMetrics {
    /// Total horizontal width (`max_x - min_x`).
    pub width: f64,
    /// Distance from baseline to ascender top (positive, in user units).
    pub ascent: f64,
    /// Distance from baseline to descender bottom (positive, in user units).
    pub descent: f64,
    /// Leftmost X coordinate in SVG coordinates.
    pub min_x: f64,
    /// Topmost Y coordinate in SVG Y-down coordinates.
    pub min_y: f64,
    /// Rightmost X coordinate in SVG coordinates.
    pub max_x: f64,
    /// Bottommost Y coordinate in SVG Y-down coordinates.
    pub max_y: f64,
}

/// A single continuous stroke polyline in SVG Y-down user coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct StrokePolyline {
    /// Sequence of `(x, y)` points forming this stroke.
    pub points: Vec<(f64, f64)>,
}

/// Complete laid-out vector text ready for stroking or outline expansion.
#[derive(Debug, Clone, PartialEq)]
pub struct TextLayout {
    /// Glyph stroke polylines positioned in SVG Y-down coordinates.
    pub strokes: Vec<StrokePolyline>,
    /// Recommended stroke width in user units.
    pub stroke_width: f64,
    /// Axis-aligned bounding box and metrics for the laid-out text.
    pub bounds: TextMetrics,
}

/// Measures the bounding box and typographic metrics of `text` in SVG Y-down coordinates.
///
/// Supports multi-line text separated by `\n` (and `\r\n`) using a line height of
/// `1.25 * font_size`. `y` is the SVG baseline of the first line.
pub fn measure_text(
    text: &str,
    font_size: f64,
    x: f64,
    y: f64,
    anchor: TextAnchor,
    letter_spacing: f64,
) -> TextMetrics {
    measure_text_with_family(
        text,
        font_size,
        x,
        y,
        anchor,
        letter_spacing,
        FontFamily::Sans,
    )
}

/// Measures the bounding box and typographic metrics of `text` using the specified [`FontFamily`].
pub fn measure_text_with_family(
    text: &str,
    font_size: f64,
    x: f64,
    y: f64,
    anchor: TextAnchor,
    letter_spacing: f64,
    family: FontFamily,
) -> TextMetrics {
    let font_size = sanitize_size(font_size);
    let x = sanitize_coord(x);
    let y = sanitize_coord(y);
    let letter_spacing = sanitize_coord(letter_spacing);

    let ascent = ASCENDER * font_size;
    let descent = (-DESCENDER) * font_size;

    let mut max_width: f64 = 0.0;
    let mut line_count: usize = 0;

    for raw_line in text.split('\n') {
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        let w = measure_line_width(line, font_size, letter_spacing, family);
        if w > max_width {
            max_width = w;
        }
        line_count += 1;
    }

    let line_count = line_count.max(1);
    let (min_x, max_x) = match anchor {
        TextAnchor::Start => (x, x + max_width),
        TextAnchor::Middle => (x - 0.5 * max_width, x + 0.5 * max_width),
        TextAnchor::End => (x - max_width, x),
    };

    let min_y = y - ascent;
    let last_baseline = y + ((line_count - 1) as f64) * LINE_HEIGHT * font_size;
    let max_y = last_baseline + descent;

    TextMetrics {
        width: max_width,
        ascent,
        descent,
        min_x,
        min_y,
        max_x,
        max_y,
    }
}

/// Lays out `text` into positioned stroke polylines in SVG Y-down coordinates.
///
/// - `bold` increases stroke thickness from `~0.078 * font_size` to `~0.115 * font_size`.
/// - `italic` applies a `-12°` horizontal shear around each line's baseline so glyph tops slant right.
/// - Supports multi-line text separated by `\n` with `1.25 * font_size` line height.
#[allow(clippy::too_many_arguments)]
pub fn layout_text(
    text: &str,
    font_size: f64,
    x: f64,
    y: f64,
    anchor: TextAnchor,
    bold: bool,
    italic: bool,
    letter_spacing: f64,
) -> TextLayout {
    layout_text_with_family(
        text,
        font_size,
        x,
        y,
        anchor,
        bold,
        italic,
        letter_spacing,
        FontFamily::Sans,
    )
}

/// Lays out `text` into positioned stroke polylines using the specified [`FontFamily`].
#[allow(clippy::too_many_arguments)]
pub fn layout_text_with_family(
    text: &str,
    font_size: f64,
    x: f64,
    y: f64,
    anchor: TextAnchor,
    bold: bool,
    italic: bool,
    letter_spacing: f64,
    family: FontFamily,
) -> TextLayout {
    let font_size = sanitize_size(font_size);
    let x = sanitize_coord(x);
    let y = sanitize_coord(y);
    let letter_spacing = sanitize_coord(letter_spacing);

    let stroke_width = font_size
        * match (family, bold) {
            (FontFamily::Sans, false) => REGULAR_STROKE_FACTOR,
            (FontFamily::Sans, true) => BOLD_STROKE_FACTOR,
            (FontFamily::Serif, false) => SERIF_REGULAR_STROKE_FACTOR,
            (FontFamily::Serif, true) => SERIF_BOLD_STROKE_FACTOR,
        };
    let mut bounds =
        measure_text_with_family(text, font_size, x, y, anchor, letter_spacing, family);

    if font_size == 0.0 {
        return TextLayout {
            strokes: Vec::new(),
            stroke_width: 0.0,
            bounds,
        };
    }

    let shear = if italic {
        ITALIC_DEGREES.to_radians().tan()
    } else {
        0.0
    };

    let mut strokes = Vec::new();
    let half_w = stroke_width * 0.5;

    for (line_idx, raw_line) in text.split('\n').enumerate() {
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        let line_width = measure_line_width(line, font_size, letter_spacing, family);
        let line_y = y + (line_idx as f64) * LINE_HEIGHT * font_size;
        let mut cursor_x = match anchor {
            TextAnchor::Start => x,
            TextAnchor::Middle => x - 0.5 * line_width,
            TextAnchor::End => x - line_width,
        };

        let mut chars = line.chars().peekable();
        while let Some(ch) = chars.next() {
            let glyph = glyph_for_char_family(ch, family);
            for raw_stroke in &glyph.strokes {
                let mut points = Vec::with_capacity(raw_stroke.len());
                for &(gx, gy) in raw_stroke {
                    let sx = cursor_x + (gx + gy * shear) * font_size;
                    let sy = line_y - gy * font_size;
                    if italic || bold {
                        if sx - half_w < bounds.min_x {
                            bounds.min_x = sx - half_w;
                        }
                        if sx + half_w > bounds.max_x {
                            bounds.max_x = sx + half_w;
                        }
                        if sy - half_w < bounds.min_y {
                            bounds.min_y = sy - half_w;
                        }
                        if sy + half_w > bounds.max_y {
                            bounds.max_y = sy + half_w;
                        }
                    }
                    points.push((sx, sy));
                }
                if !points.is_empty() {
                    strokes.push(StrokePolyline { points });
                }
            }

            cursor_x += glyph.advance * font_size;
            if chars.peek().is_some() && glyph.advance > 0.0 {
                cursor_x += letter_spacing;
            }
        }
    }

    bounds.width = (bounds.max_x - bounds.min_x).max(0.0);

    TextLayout {
        strokes,
        stroke_width,
        bounds,
    }
}

/// Expands laid-out glyph strokes into closed filled outline polygons in SVG Y-down coordinates.
///
/// Each stroke polyline is expanded by `stroke_width / 2` with round caps and round/miter
/// joins so the resulting contours can be rendered directly with `fill` (matching Inkscape's
/// `--export-text-to-path` / `object-to-path` behavior). Closed glyph loops such as `O`, `0`,
/// `o`, and `8` emit an outer contour and an opposite-winding inner hole contour.
#[allow(clippy::too_many_arguments)]
pub fn text_to_outlined_polygons(
    text: &str,
    font_size: f64,
    x: f64,
    y: f64,
    anchor: TextAnchor,
    bold: bool,
    italic: bool,
    letter_spacing: f64,
) -> Vec<Vec<(f64, f64)>> {
    text_to_outlined_polygons_with_family(
        text,
        font_size,
        x,
        y,
        anchor,
        bold,
        italic,
        letter_spacing,
        FontFamily::Sans,
    )
}

/// Expands laid-out glyph strokes into closed filled outline polygons using [`FontFamily`].
#[allow(clippy::too_many_arguments)]
pub fn text_to_outlined_polygons_with_family(
    text: &str,
    font_size: f64,
    x: f64,
    y: f64,
    anchor: TextAnchor,
    bold: bool,
    italic: bool,
    letter_spacing: f64,
    family: FontFamily,
) -> Vec<Vec<(f64, f64)>> {
    let layout = layout_text_with_family(
        text,
        font_size,
        x,
        y,
        anchor,
        bold,
        italic,
        letter_spacing,
        family,
    );
    if layout.strokes.is_empty() || layout.stroke_width <= 0.0 {
        return Vec::new();
    }

    let half_w = layout.stroke_width * 0.5;
    let mut polygons = Vec::with_capacity(layout.strokes.len());
    for stroke in &layout.strokes {
        polygons.extend(expand_stroke_to_polygons(&stroke.points, half_w));
    }
    polygons
}

/// Converts `text` directly into a compact, valid SVG `<path d="...">` string of filled outlines.
///
/// Returns an empty string if the text contains no visible strokes (e.g., empty or whitespace-only).
#[allow(clippy::too_many_arguments)]
pub fn text_to_svg_path_d(
    text: &str,
    font_size: f64,
    x: f64,
    y: f64,
    anchor: TextAnchor,
    bold: bool,
    italic: bool,
    letter_spacing: f64,
) -> String {
    text_to_svg_path_d_with_family(
        text,
        font_size,
        x,
        y,
        anchor,
        bold,
        italic,
        letter_spacing,
        FontFamily::Sans,
    )
}

/// Converts `text` into an SVG `<path d="...">` string using the specified [`FontFamily`].
#[allow(clippy::too_many_arguments)]
pub fn text_to_svg_path_d_with_family(
    text: &str,
    font_size: f64,
    x: f64,
    y: f64,
    anchor: TextAnchor,
    bold: bool,
    italic: bool,
    letter_spacing: f64,
    family: FontFamily,
) -> String {
    let polygons = text_to_outlined_polygons_with_family(
        text,
        font_size,
        x,
        y,
        anchor,
        bold,
        italic,
        letter_spacing,
        family,
    );
    polygons_to_svg_path_d(&polygons)
}

fn measure_line_width(line: &str, font_size: f64, letter_spacing: f64, family: FontFamily) -> f64 {
    if font_size == 0.0 {
        return 0.0;
    }
    let mut width = 0.0;
    let mut visible_count: usize = 0;
    for ch in line.chars() {
        let adv = glyph_advance_family(ch, family);
        if adv > 0.0 {
            width += adv * font_size;
            visible_count += 1;
        }
    }
    if visible_count > 1 {
        width += ((visible_count - 1) as f64) * letter_spacing;
    }
    width.max(0.0)
}

#[inline]
fn sanitize_size(v: f64) -> f64 {
    if v.is_finite() && v > 0.0 {
        v
    } else {
        0.0
    }
}

#[inline]
fn sanitize_coord(v: f64) -> f64 {
    if v.is_finite() {
        v
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_printable_ascii_layout_and_outline_cleanly() {
        for code in 32u8..=126u8 {
            let ch = code as char;
            let s = ch.to_string();

            let metrics = measure_text(&s, 24.0, 10.0, 40.0, TextAnchor::Start, 0.0);
            assert!(
                metrics.width.is_finite() && metrics.width > 0.0,
                "char {ch:?}"
            );
            assert!(metrics.ascent.is_finite() && metrics.ascent > 0.0);
            assert!(metrics.descent.is_finite() && metrics.descent > 0.0);
            assert!(metrics.min_x.is_finite() && metrics.max_x.is_finite());
            assert!(metrics.min_y.is_finite() && metrics.max_y.is_finite());
            assert!(metrics.min_x < metrics.max_x, "char {ch:?}");
            assert!(metrics.min_y < metrics.max_y, "char {ch:?}");

            for &(bold, italic) in &[(false, false), (true, false), (false, true), (true, true)] {
                let layout =
                    layout_text(&s, 24.0, 10.0, 40.0, TextAnchor::Start, bold, italic, 0.0);
                assert!(layout.stroke_width.is_finite() && layout.stroke_width > 0.0);
                for stroke in &layout.strokes {
                    assert!(
                        stroke.points.len() >= 2,
                        "char {ch:?} has degenerate stroke"
                    );
                    for &(px, py) in &stroke.points {
                        assert!(
                            px.is_finite() && py.is_finite(),
                            "non-finite point for {ch:?}"
                        );
                    }
                }

                let polys = text_to_outlined_polygons(
                    &s,
                    24.0,
                    10.0,
                    40.0,
                    TextAnchor::Start,
                    bold,
                    italic,
                    0.0,
                );
                let path_d =
                    text_to_svg_path_d(&s, 24.0, 10.0, 40.0, TextAnchor::Start, bold, italic, 0.0);

                if ch == ' ' {
                    assert!(layout.strokes.is_empty());
                    assert!(polys.is_empty());
                    assert!(path_d.is_empty());
                } else {
                    assert!(
                        !layout.strokes.is_empty(),
                        "char {ch:?} should have strokes"
                    );
                    assert!(
                        !polys.is_empty(),
                        "char {ch:?} should have outline polygons"
                    );
                    for poly in &polys {
                        assert!(poly.len() >= 3, "char {ch:?} polygon has < 3 vertices");
                        for &(px, py) in poly {
                            assert!(
                                px.is_finite() && py.is_finite(),
                                "non-finite polygon vertex for {ch:?}"
                            );
                        }
                    }
                    assert!(path_d.starts_with('M'), "char {ch:?} path_d={path_d}");
                    assert!(path_d.ends_with('Z'), "char {ch:?} path_d={path_d}");
                    assert!(!path_d.contains("NaN") && !path_d.contains("inf"));
                }
            }
        }
    }

    #[test]
    fn fallback_notdef_for_non_ascii() {
        let layout = layout_text("é中", 20.0, 0.0, 20.0, TextAnchor::Start, false, false, 0.0);
        assert_eq!(layout.strokes.len(), 2);
        let polys =
            text_to_outlined_polygons("é", 20.0, 0.0, 20.0, TextAnchor::Start, false, false, 0.0);
        // Closed box emits outer + inner contour.
        assert_eq!(polys.len(), 2);
    }

    #[test]
    fn proportional_widths() {
        let w_i = measure_text("iii", 20.0, 0.0, 0.0, TextAnchor::Start, 0.0).width;
        let w_n = measure_text("nnn", 20.0, 0.0, 0.0, TextAnchor::Start, 0.0).width;
        let w_w = measure_text("WWW", 20.0, 0.0, 0.0, TextAnchor::Start, 0.0).width;
        assert!(w_i < w_n, "expected iii ({w_i}) < nnn ({w_n})");
        assert!(w_n < w_w, "expected nnn ({w_n}) < WWW ({w_w})");

        let w_dots = measure_text("...", 20.0, 0.0, 0.0, TextAnchor::Start, 0.0).width;
        let w_m = measure_text("MMM", 20.0, 0.0, 0.0, TextAnchor::Start, 0.0).width;
        assert!(w_dots < w_m);
    }

    #[test]
    fn text_anchors_position_correctly() {
        let start = measure_text("Hello", 20.0, 100.0, 50.0, TextAnchor::Start, 0.0);
        let middle = measure_text("Hello", 20.0, 100.0, 50.0, TextAnchor::Middle, 0.0);
        let end = measure_text("Hello", 20.0, 100.0, 50.0, TextAnchor::End, 0.0);

        assert!((start.width - middle.width).abs() < 1e-9);
        assert!((start.width - end.width).abs() < 1e-9);

        assert!((start.min_x - 100.0).abs() < 1e-9);
        assert!((start.max_x - (100.0 + start.width)).abs() < 1e-9);

        assert!((middle.min_x - (100.0 - 0.5 * middle.width)).abs() < 1e-9);
        assert!((middle.max_x - (100.0 + 0.5 * middle.width)).abs() < 1e-9);

        assert!((end.min_x - (100.0 - end.width)).abs() < 1e-9);
        assert!((end.max_x - 100.0).abs() < 1e-9);

        // Verify stroke coordinates shift accordingly.
        let l_start = layout_text("H", 20.0, 100.0, 50.0, TextAnchor::Start, false, false, 0.0);
        let l_mid = layout_text(
            "H",
            20.0,
            100.0,
            50.0,
            TextAnchor::Middle,
            false,
            false,
            0.0,
        );
        let l_end = layout_text("H", 20.0, 100.0, 50.0, TextAnchor::End, false, false, 0.0);
        let dx_mid = l_start.strokes[0].points[0].0 - l_mid.strokes[0].points[0].0;
        let dx_end = l_start.strokes[0].points[0].0 - l_end.strokes[0].points[0].0;
        assert!((dx_mid - 0.5 * l_start.bounds.width).abs() < 1e-9);
        assert!((dx_end - l_start.bounds.width).abs() < 1e-9);
    }

    #[test]
    fn multiline_bounding_box_and_line_height() {
        let single = measure_text("Line 1", 20.0, 10.0, 50.0, TextAnchor::Start, 0.0);
        let multi = measure_text(
            "Line 1\nLonger Line 2\nL3",
            20.0,
            10.0,
            50.0,
            TextAnchor::Start,
            0.0,
        );
        let longest = measure_text("Longer Line 2", 20.0, 10.0, 50.0, TextAnchor::Start, 0.0);

        assert!((multi.width - longest.width).abs() < 1e-9);
        assert!((multi.min_y - single.min_y).abs() < 1e-9);
        assert!((multi.min_y - (50.0 - 0.80 * 20.0)).abs() < 1e-9);

        // 3 lines -> 2 line steps of 1.25 * font_size below first baseline, plus descent.
        let expected_max_y = 50.0 + 2.0 * 1.25 * 20.0 + 0.20 * 20.0;
        assert!(
            (multi.max_y - expected_max_y).abs() < 1e-9,
            "got {} expected {}",
            multi.max_y,
            expected_max_y
        );
        assert!(multi.max_y > single.max_y);

        // CRLF should yield identical metrics to LF.
        let crlf = measure_text(
            "Line 1\r\nLonger Line 2\r\nL3",
            20.0,
            10.0,
            50.0,
            TextAnchor::Start,
            0.0,
        );
        assert_eq!(multi, crlf);
    }

    #[test]
    fn bold_and_italic_effects() {
        let reg = layout_text("I", 100.0, 0.0, 100.0, TextAnchor::Start, false, false, 0.0);
        let bold = layout_text("I", 100.0, 0.0, 100.0, TextAnchor::Start, true, false, 0.0);
        let italic = layout_text("I", 100.0, 0.0, 100.0, TextAnchor::Start, false, true, 0.0);

        assert!((reg.stroke_width - 7.8).abs() < 1e-9);
        assert!((bold.stroke_width - 11.5).abs() < 1e-9);
        assert!(bold.stroke_width > reg.stroke_width);

        // Stem of 'I' goes from baseline (gy=0) to cap height (gy=0.72).
        // Baseline point should remain unshifted; top point should shift right by 0.72 * tan(12deg) * 100.
        let reg_bot = reg.strokes[0].points[0];
        let reg_top = reg.strokes[0].points[1];
        let it_bot = italic.strokes[0].points[0];
        let it_top = italic.strokes[0].points[1];

        assert!((it_bot.0 - reg_bot.0).abs() < 1e-9);
        assert!((it_bot.1 - reg_bot.1).abs() < 1e-9);
        let expected_dx = 0.72 * 12.0_f64.to_radians().tan() * 100.0;
        assert!((it_top.0 - reg_top.0 - expected_dx).abs() < 1e-6);
        assert!((it_top.1 - reg_top.1).abs() < 1e-9);
    }

    #[test]
    fn letter_spacing_increases_width() {
        let base = measure_text("ABCD", 20.0, 0.0, 20.0, TextAnchor::Start, 0.0);
        let spaced = measure_text("ABCD", 20.0, 0.0, 20.0, TextAnchor::Start, 3.0);
        // 4 characters -> 3 gaps of 3.0 = +9.0.
        assert!((spaced.width - (base.width + 9.0)).abs() < 1e-9);
    }

    #[test]
    fn outlined_polygons_and_svg_path_syntax() {
        let polys = text_to_outlined_polygons(
            "Hello, World! 0123",
            36.0,
            10.0,
            50.0,
            TextAnchor::Start,
            false,
            false,
            0.5,
        );
        assert!(!polys.is_empty());
        for poly in &polys {
            assert!(poly.len() >= 3);
            for &(px, py) in poly {
                assert!(px.is_finite() && py.is_finite());
            }
        }

        // Closed loop 'O' should emit outer (+area) and inner (-area) contours.
        let o_polys =
            text_to_outlined_polygons("O", 48.0, 0.0, 48.0, TextAnchor::Start, false, false, 0.0);
        assert_eq!(o_polys.len(), 2);
        let area = |p: &[(f64, f64)]| -> f64 {
            let n = p.len();
            let mut s = 0.0;
            for i in 0..n {
                let (x0, y0) = p[i];
                let (x1, y1) = p[(i + 1) % n];
                s += x0 * y1 - x1 * y0;
            }
            0.5 * s
        };
        let a_outer = area(&o_polys[0]);
        let a_inner = area(&o_polys[1]);
        assert!(a_outer > 0.0, "outer area should be positive: {a_outer}");
        assert!(a_inner < 0.0, "inner area should be negative: {a_inner}");
        assert!(a_outer.abs() > a_inner.abs());

        let path_d = text_to_svg_path_d(
            "Inkless 2026!",
            32.0,
            0.0,
            32.0,
            TextAnchor::Start,
            false,
            false,
            0.0,
        );
        assert!(!path_d.is_empty());
        // Every subpath starts with 'M', contains 'L', and ends with 'Z'.
        let subpaths: Vec<&str> = path_d.split('Z').filter(|s| !s.trim().is_empty()).collect();
        assert!(!subpaths.is_empty());
        for sp in subpaths {
            let trimmed = sp.trim();
            assert!(trimmed.starts_with('M'), "subpath missing M: {trimmed}");
            assert!(trimmed.contains('L'), "subpath missing L: {trimmed}");
        }
        assert!(path_d.ends_with('Z'));
    }

    #[test]
    fn degenerate_inputs_never_produce_nan() {
        for &fs in &[0.0, -10.0, f64::NAN, f64::INFINITY] {
            let m = measure_text(
                "Test",
                fs,
                f64::NAN,
                f64::INFINITY,
                TextAnchor::Middle,
                f64::NAN,
            );
            assert!(m.width.is_finite() && m.min_x.is_finite() && m.max_y.is_finite());
            let l = layout_text("Test", fs, 0.0, 0.0, TextAnchor::Start, true, true, 0.0);
            assert!(l.strokes.is_empty());
            assert_eq!(l.stroke_width, 0.0);
            let d = text_to_svg_path_d("Test", fs, 0.0, 0.0, TextAnchor::Start, false, false, 0.0);
            assert!(d.is_empty());
        }
    }

    #[test]
    fn all_ascii_glyphs_fit_within_em_cell_and_are_distinct() {
        use std::collections::HashSet;

        let mut fingerprints = HashSet::new();
        for code in 33u8..=126u8 {
            let ch = code as char;
            let s = ch.to_string();
            let layout = layout_text(&s, 100.0, 0.0, 100.0, TextAnchor::Start, false, false, 0.0);
            let m = layout.bounds;

            for stroke in &layout.strokes {
                for &(px, py) in &stroke.points {
                    assert!(
                        px >= m.min_x - 1.0 && px <= m.max_x + 1.0,
                        "char {ch:?} x={px} outside [{}, {}]",
                        m.min_x,
                        m.max_x
                    );
                    assert!(
                        py >= m.min_y - 1.0 && py <= m.max_y + 1.0,
                        "char {ch:?} y={py} outside [{}, {}]",
                        m.min_y,
                        m.max_y
                    );
                }
            }

            let d = text_to_svg_path_d(&s, 24.0, 0.0, 24.0, TextAnchor::Start, false, false, 0.0);
            assert!(
                fingerprints.insert(d),
                "duplicate glyph path detected for char {ch:?}"
            );
        }
    }

    #[test]
    fn closed_loop_glyphs_preserve_open_counters_in_regular_and_bold() {
        let area = |p: &[(f64, f64)]| -> f64 {
            let n = p.len();
            let mut s = 0.0;
            for i in 0..n {
                let (x0, y0) = p[i];
                let (x1, y1) = p[(i + 1) % n];
                s += x0 * y1 - x1 * y0;
            }
            0.5 * s
        };

        for ch in [
            'O', '0', 'o', 'Q', '8', '%', '@', 'a', 'b', 'd', 'g', 'p', 'q', '6', '9',
        ] {
            let s = ch.to_string();
            for bold in [false, true] {
                let polys = text_to_outlined_polygons(
                    &s,
                    48.0,
                    0.0,
                    48.0,
                    TextAnchor::Start,
                    bold,
                    false,
                    0.0,
                );
                let pos_count = polys.iter().filter(|p| area(p) > 0.0).count();
                let neg_count = polys.iter().filter(|p| area(p) < 0.0).count();
                assert!(
                    pos_count >= 1 && neg_count >= 1,
                    "char {ch:?} (bold={bold}) expected outer and inner contours, got pos={pos_count} neg={neg_count}"
                );
            }
        }
    }

    #[test]
    fn unicode_math_and_typographic_glyphs_layout_cleanly() {
        let notdef_d = text_to_svg_path_d(
            "\u{4E2D}",
            24.0,
            0.0,
            24.0,
            TextAnchor::Start,
            false,
            false,
            0.0,
        );
        let chars = [
            '–', '—', '−', '·', '•', '…', '‘', '’', '“', '”', '°', 'Ā', '⊂', '⊆', '⊊', '⊃', '⊇',
            '⊋', '∈', '∉', '∩', '∪', '∅', '≠', '≟', '≤', '≥', '≈', '≡', '×', '÷', '±', '∞', '∀',
            '∃', '¬', '∧', '∨', '⊕', '→', '←', '↔', '↑', '↓', '⇒', '⇔', '⁰', '¹', '²', '³', 'ⁿ',
            'ᵏ', 'ᴬ', 'ᴮ', 'ᴾ', '⁻', '⁺', '₀', '₁', '₂', 'ₚ', 'ₗ', 'ₖ', 'Σ', 'Π', 'Δ', 'Ω', 'Θ',
            'Λ', 'ε', 'λ', 'π', 'φ',
        ];
        for ch in chars {
            let s = ch.to_string();
            let layout = layout_text(&s, 100.0, 0.0, 100.0, TextAnchor::Start, false, false, 0.0);
            let m = layout.bounds;
            assert!(!layout.strokes.is_empty(), "char {ch:?} has no strokes");
            for stroke in &layout.strokes {
                for &(px, py) in &stroke.points {
                    assert!(
                        px >= m.min_x - 1.0 && px <= m.max_x + 1.0,
                        "char {ch:?} x={px} outside [{}, {}]",
                        m.min_x,
                        m.max_x
                    );
                    assert!(
                        py >= m.min_y - 1.0 && py <= m.max_y + 1.0,
                        "char {ch:?} y={py} outside [{}, {}]",
                        m.min_y,
                        m.max_y
                    );
                }
            }
            for bold in [false, true] {
                let d =
                    text_to_svg_path_d(&s, 24.0, 0.0, 24.0, TextAnchor::Start, bold, false, 0.0);
                assert!(d.starts_with('M') && d.ends_with('Z'), "char {ch:?}");
                assert!(!d.contains("NaN") && !d.contains("inf"));
                if !bold {
                    assert_ne!(d, notdef_d, "char {ch:?} fell back to .notdef");
                }
            }
        }
    }

    #[test]
    fn serif_family_and_radical_glyph_layout_cleanly() {
        let sans = layout_text_with_family(
            "PSPACE",
            24.0,
            0.0,
            24.0,
            TextAnchor::Start,
            false,
            false,
            0.0,
            FontFamily::Sans,
        );
        let serif = layout_text_with_family(
            "PSPACE",
            24.0,
            0.0,
            24.0,
            TextAnchor::Start,
            false,
            false,
            0.0,
            FontFamily::Serif,
        );
        // Serif adds cap/foot serif strokes and uses finer academic print stroke weight.
        assert!(serif.strokes.len() > sans.strokes.len());
        assert!(serif.stroke_width < sans.stroke_width);

        // Verify all printable ASCII glyphs in Serif fit cleanly inside their em cell.
        for code in 33u8..=126u8 {
            let ch = code as char;
            let s = ch.to_string();
            let layout = layout_text_with_family(
                &s,
                100.0,
                0.0,
                100.0,
                TextAnchor::Start,
                false,
                false,
                0.0,
                FontFamily::Serif,
            );
            let m = layout.bounds;
            for stroke in &layout.strokes {
                for &(px, py) in &stroke.points {
                    assert!(
                        px >= m.min_x - 1.0 && px <= m.max_x + 1.0,
                        "serif char {ch:?} x={px} outside [{}, {}]",
                        m.min_x,
                        m.max_x
                    );
                    assert!(
                        py >= m.min_y - 1.0 && py <= m.max_y + 1.0,
                        "serif char {ch:?} y={py} outside [{}, {}]",
                        m.min_y,
                        m.max_y
                    );
                }
            }
        }

        let sqrt_d = text_to_svg_path_d_with_family(
            "√(t log t)",
            20.0,
            0.0,
            20.0,
            TextAnchor::Start,
            true,
            false,
            0.0,
            FontFamily::Serif,
        );
        assert!(sqrt_d.starts_with('M') && sqrt_d.ends_with('Z'));
        assert!(!sqrt_d.contains("NaN") && !sqrt_d.contains("inf"));
    }
}
