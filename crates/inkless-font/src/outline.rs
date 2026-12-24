//! Stroke-to-filled-outline polygon expansion and compact SVG path formatting.
//!
//! Converts single-stroke glyph polylines into closed filled outline polygons
//! with round caps, round outer joins, and crisp mitered inner joins.
//! Outer contours are normalized to consistent positive signed area and closed-loop
//! inner hole contours to negative signed area so overlapping strokes union cleanly
//! under SVG's default `nonzero` fill rule while enclosed counters remain open
//! under both `nonzero` and `evenodd` fill rules.

use std::f64::consts::PI;
use std::fmt::Write as _;

const CAP_SEGMENTS: usize = 8;

/// Expands a single stroke polyline into one or two closed outline polygons.
///
/// - Open strokes produce 1 closed polygon with round end caps.
/// - Closed loops (`first == last`) produce `[outer, inner]` when the inner
///   hole remains open, or `[outer]` if the inner contour collapses.
/// - Single-point strokes produce 1 circular polygon.
pub(crate) fn expand_stroke_to_polygons(
    points: &[(f64, f64)],
    half_width: f64,
) -> Vec<Vec<(f64, f64)>> {
    if points.is_empty() || !half_width.is_finite() || half_width <= 0.0 {
        return Vec::new();
    }

    let eps = (half_width * 1e-5).max(1e-9);
    let cleaned = dedup_consecutive(points, eps);
    if cleaned.is_empty() {
        return Vec::new();
    }

    // Check if the stroke forms a closed loop.
    if cleaned.len() >= 4 && dist(*cleaned.first().unwrap(), *cleaned.last().unwrap()) <= eps {
        let ring = &cleaned[..cleaned.len() - 1];
        return expand_closed_ring(ring, half_width, eps);
    }

    if cleaned.len() == 1 {
        let mut circle = build_circle(cleaned[0], half_width, CAP_SEGMENTS * 2);
        ensure_winding(&mut circle, true);
        return vec![circle];
    }

    let mut poly = expand_open_polyline(&cleaned, half_width, eps);
    if poly.len() < 3 {
        return Vec::new();
    }
    ensure_winding(&mut poly, true);
    vec![poly]
}

/// Formats filled outline polygons into a compact, valid SVG `d` path string (`M ... L ... Z`).
pub(crate) fn polygons_to_svg_path_d(polygons: &[Vec<(f64, f64)>]) -> String {
    let mut out = String::new();
    for poly in polygons {
        if poly.len() < 3 {
            continue;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push('M');
        push_coord(&mut out, poly[0].0);
        out.push(' ');
        push_coord(&mut out, poly[0].1);
        for &(x, y) in &poly[1..] {
            out.push_str(" L");
            push_coord(&mut out, x);
            out.push(' ');
            push_coord(&mut out, y);
        }
        out.push_str(" Z");
    }
    out
}

fn expand_open_polyline(pts: &[(f64, f64)], r: f64, eps: f64) -> Vec<(f64, f64)> {
    let mut out = Vec::with_capacity(pts.len() * 4 + CAP_SEGMENTS * 2);

    // 1. Forward +normal side.
    emit_open_side(&mut out, pts, r);

    // 2. Round end cap at last point.
    let n = pts.len();
    let (d_end, _) = unit_dir(pts[n - 2], pts[n - 1]);
    let n_end = (-d_end.1, d_end.0);
    let a_end = n_end.1.atan2(n_end.0);
    emit_arc_sweep(&mut out, pts[n - 1], r, a_end, -PI, CAP_SEGMENTS, false);

    // 3. Reversed polyline +normal side (= original -normal side).
    let rev: Vec<(f64, f64)> = pts.iter().copied().rev().collect();
    emit_open_side(&mut out, &rev, r);

    // 4. Round start cap at first point.
    let (d_start_rev, _) = unit_dir(rev[n - 2], rev[n - 1]);
    let n_start_rev = (-d_start_rev.1, d_start_rev.0);
    let a_start = n_start_rev.1.atan2(n_start_rev.0);
    emit_arc_sweep(&mut out, pts[0], r, a_start, -PI, CAP_SEGMENTS, false);

    cleanup_polygon(out, eps)
}

fn emit_open_side(out: &mut Vec<(f64, f64)>, pts: &[(f64, f64)], r: f64) {
    let n = pts.len();
    debug_assert!(n >= 2);

    let (mut d_prev, mut len_prev) = unit_dir(pts[0], pts[1]);
    let n0 = (-d_prev.1, d_prev.0);
    out.push((pts[0].0 + r * n0.0, pts[0].1 + r * n0.1));

    for i in 1..(n - 1) {
        let (d_next, len_next) = unit_dir(pts[i], pts[i + 1]);
        emit_offset_corner(out, pts[i], d_prev, len_prev, d_next, len_next, r);
        d_prev = d_next;
        len_prev = len_next;
    }

    let n_last = (-d_prev.1, d_prev.0);
    let last = pts[n - 1];
    out.push((last.0 + r * n_last.0, last.1 + r * n_last.1));
}

fn expand_closed_ring(ring: &[(f64, f64)], r: f64, eps: f64) -> Vec<Vec<(f64, f64)>> {
    let pos_raw = offset_closed_ring(ring, r, eps);
    let rev_ring: Vec<(f64, f64)> = ring.iter().copied().rev().collect();
    let neg_raw = offset_closed_ring(&rev_ring, r, eps);

    let area_pos = signed_area(&pos_raw);
    let area_neg = signed_area(&neg_raw);

    let (mut outer, outer_area, mut inner, inner_area) = if area_pos.abs() >= area_neg.abs() {
        (pos_raw, area_pos, neg_raw, area_neg)
    } else {
        (neg_raw, area_neg, pos_raw, area_pos)
    };

    if outer.len() < 3 || outer_area.abs() <= eps * eps {
        return Vec::new();
    }

    // Inner hole is valid only if it preserved the opposite orientation to the
    // outer contour (meaning it did not invert/collapse past the center).
    let inner_valid =
        inner.len() >= 3 && inner_area * outer_area < 0.0 && inner_area.abs() > 1e-4 * r * r;

    ensure_winding(&mut outer, true);
    if inner_valid {
        ensure_winding(&mut inner, false);
        vec![outer, inner]
    } else {
        vec![outer]
    }
}

fn offset_closed_ring(ring: &[(f64, f64)], r: f64, eps: f64) -> Vec<(f64, f64)> {
    let m = ring.len();
    let mut out = Vec::with_capacity(m * 2);
    for i in 0..m {
        let prev = ring[(i + m - 1) % m];
        let curr = ring[i];
        let next = ring[(i + 1) % m];
        let (d_prev, len_prev) = unit_dir(prev, curr);
        let (d_next, len_next) = unit_dir(curr, next);
        emit_offset_corner(&mut out, curr, d_prev, len_prev, d_next, len_next, r);
    }
    cleanup_polygon(out, eps)
}

fn emit_offset_corner(
    out: &mut Vec<(f64, f64)>,
    p: (f64, f64),
    d_prev: (f64, f64),
    len_prev: f64,
    d_next: (f64, f64),
    len_next: f64,
    r: f64,
) {
    let n_prev = (-d_prev.1, d_prev.0);
    let n_next = (-d_next.1, d_next.0);
    let cross = d_prev.0 * d_next.1 - d_prev.1 * d_next.0;
    let dot = (d_prev.0 * d_next.0 + d_prev.1 * d_next.1).clamp(-1.0, 1.0);

    if cross.abs() < 1e-7 {
        if dot > 0.0 {
            // Collinear continuation.
            out.push((p.0 + r * n_next.0, p.1 + r * n_next.1));
        } else {
            // 180-degree foldback: round cap around p.
            let a0 = n_prev.1.atan2(n_prev.0);
            emit_arc_sweep(out, p, r, a0, -PI, CAP_SEGMENTS, true);
        }
        return;
    }

    if cross < 0.0 {
        // Outer corner on the +normal side: emit smooth round join arc.
        let a0 = n_prev.1.atan2(n_prev.0);
        let turn = (-cross).atan2(dot); // in (0, PI)
        let steps = ((turn / (PI / 8.0)).ceil() as usize).max(1);
        emit_arc_sweep(out, p, r, a0, -turn, steps, true);
    } else {
        // Inner corner on the +normal side: compute exact miter intersection if safe.
        let denom = 1.0 + dot;
        if denom > 1e-6 {
            let bx = n_prev.0 + n_next.0;
            let by = n_prev.1 + n_next.1;
            let scale = r / denom;
            let t = r * cross / denom;
            let miter_dist = (bx * bx + by * by).sqrt() * scale;
            if t <= 0.95 * len_prev.min(len_next) && miter_dist <= 6.0 * r {
                out.push((p.0 + bx * scale, p.1 + by * scale));
                return;
            }
        }
        // Fallback for extreme acute corners on very short segments: stay inside stroke.
        out.push(p);
    }
}

fn emit_arc_sweep(
    out: &mut Vec<(f64, f64)>,
    center: (f64, f64),
    r: f64,
    start_angle: f64,
    delta_angle: f64,
    steps: usize,
    include_start: bool,
) {
    let start_idx = if include_start { 0 } else { 1 };
    for k in start_idx..=steps {
        let t = k as f64 / steps as f64;
        let a = start_angle + delta_angle * t;
        out.push((center.0 + r * a.cos(), center.1 + r * a.sin()));
    }
}

fn build_circle(center: (f64, f64), r: f64, steps: usize) -> Vec<(f64, f64)> {
    let steps = steps.max(8);
    let mut pts = Vec::with_capacity(steps);
    for i in 0..steps {
        let a = (i as f64 / steps as f64) * 2.0 * PI;
        pts.push((center.0 + r * a.cos(), center.1 + r * a.sin()));
    }
    pts
}

fn dedup_consecutive(points: &[(f64, f64)], eps: f64) -> Vec<(f64, f64)> {
    let mut out = Vec::with_capacity(points.len());
    for &p in points {
        if !p.0.is_finite() || !p.1.is_finite() {
            continue;
        }
        if let Some(&last) = out.last() {
            if dist(last, p) <= eps {
                continue;
            }
        }
        out.push(p);
    }
    out
}

fn cleanup_polygon(points: Vec<(f64, f64)>, eps: f64) -> Vec<(f64, f64)> {
    let mut out = dedup_consecutive(&points, eps);
    while out.len() >= 2 && dist(*out.first().unwrap(), *out.last().unwrap()) <= eps {
        out.pop();
    }
    out
}

fn signed_area(poly: &[(f64, f64)]) -> f64 {
    if poly.len() < 3 {
        return 0.0;
    }
    let mut sum = 0.0;
    let n = poly.len();
    for i in 0..n {
        let (x0, y0) = poly[i];
        let (x1, y1) = poly[(i + 1) % n];
        sum += x0 * y1 - x1 * y0;
    }
    0.5 * sum
}

fn ensure_winding(poly: &mut [(f64, f64)], positive: bool) {
    let area = signed_area(poly);
    if (positive && area < 0.0) || (!positive && area > 0.0) {
        poly.reverse();
    }
}

#[inline]
fn dist(a: (f64, f64), b: (f64, f64)) -> f64 {
    let dx = b.0 - a.0;
    let dy = b.1 - a.1;
    (dx * dx + dy * dy).sqrt()
}

#[inline]
fn unit_dir(a: (f64, f64), b: (f64, f64)) -> ((f64, f64), f64) {
    let dx = b.0 - a.0;
    let dy = b.1 - a.1;
    let len = (dx * dx + dy * dy).sqrt();
    if len <= 1e-12 {
        ((1.0, 0.0), 0.0)
    } else {
        ((dx / len, dy / len), len)
    }
}

fn push_coord(buf: &mut String, v: f64) {
    let rounded = (v * 1000.0).round() / 1000.0;
    if rounded == 0.0 {
        buf.push('0');
        return;
    }
    let start = buf.len();
    let _ = write!(buf, "{rounded:.3}");
    if buf[start..].contains('.') {
        while buf.ends_with('0') {
            buf.pop();
        }
        if buf.ends_with('.') {
            buf.pop();
        }
    }
}
