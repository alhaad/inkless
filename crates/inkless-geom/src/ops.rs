//! Path operations and Inkscape Live Path Effects (LPEs):
//! simplification, offsetting, stroke-to-path, fillet/chamfer, mirror symmetry, and PowerStroke.

use std::f64::consts::{PI, TAU};

use crate::boolean::union_polygon_rings;
use crate::{boolean_op, BoolOp, Path, PathCmd, Point, Subpath, Transform};

/// Corner join style for strokes and offsets.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum LineJoin {
    Miter,
    Round,
    Bevel,
}

/// Endpoint cap style for open stroked paths.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum LineCap {
    Butt,
    Round,
    Square,
}

/// Simplifies a path using the Ramer-Douglas-Peucker algorithm within `tolerance`.
pub fn simplify_path(path: &Path, tolerance: f64) -> Path {
    if path.is_empty() {
        return Path::new();
    }
    let tol = tolerance.max(1e-9);
    let flat_tol = (tol * 0.25).clamp(1e-5, 0.5);
    let subpaths = path.flatten(flat_tol);
    let mut out = Vec::with_capacity(subpaths.len());

    for sp in subpaths {
        if sp.points.len() <= 2 {
            out.push(sp);
            continue;
        }
        let simplified = if sp.closed {
            rdp_closed(&sp.points, tol)
        } else {
            rdp_open(&sp.points, tol)
        };
        out.push(Subpath::new(simplified, sp.closed));
    }
    Path::from_subpaths(&out)
}

fn rdp_open(pts: &[Point], tol: f64) -> Vec<Point> {
    if pts.len() <= 2 {
        return pts.to_vec();
    }
    let mut keep = vec![false; pts.len()];
    keep[0] = true;
    keep[pts.len() - 1] = true;
    rdp_mark(pts, 0, pts.len() - 1, tol * tol, &mut keep);
    pts.iter()
        .enumerate()
        .filter_map(|(i, &p)| keep[i].then_some(p))
        .collect()
}

fn rdp_closed(pts: &[Point], tol: f64) -> Vec<Point> {
    let n = pts.len();
    if n <= 3 {
        return pts.to_vec();
    }
    // Split closed ring at vertex farthest from pts[0] to avoid seam bias.
    let mut split = 1;
    let mut max_d2 = -1.0;
    for (i, &p) in pts.iter().enumerate().skip(1) {
        let d2 = pts[0].dist_sq(p);
        if d2 > max_d2 {
            max_d2 = d2;
            split = i;
        }
    }

    let first_half = rdp_open(&pts[0..=split], tol);
    let mut second_input = Vec::with_capacity(n - split + 1);
    second_input.extend_from_slice(&pts[split..]);
    second_input.push(pts[0]);
    let second_half = rdp_open(&second_input, tol);

    let mut combined = first_half;
    if second_half.len() > 2 {
        combined.extend_from_slice(&second_half[1..second_half.len() - 1]);
    }
    combined
}

fn rdp_mark(pts: &[Point], start: usize, end: usize, tol_sq: f64, keep: &mut [bool]) {
    if end <= start + 1 {
        return;
    }
    let a = pts[start];
    let b = pts[end];
    let mut max_d2 = -1.0;
    let mut best = start;
    for (i, &p) in pts.iter().enumerate().take(end).skip(start + 1) {
        let d2 = point_to_segment_dist_sq(p, a, b);
        if d2 > max_d2 {
            max_d2 = d2;
            best = i;
        }
    }
    if max_d2 > tol_sq {
        keep[best] = true;
        rdp_mark(pts, start, best, tol_sq, keep);
        rdp_mark(pts, best, end, tol_sq, keep);
    }
}

fn point_to_segment_dist_sq(p: Point, a: Point, b: Point) -> f64 {
    let ab = b - a;
    let l2 = ab.len_sq();
    if l2 <= 1e-24 {
        return p.dist_sq(a);
    }
    let t = ((p - a).dot(ab) / l2).clamp(0.0, 1.0);
    p.dist_sq(a + ab * t)
}

/// Expands a stroked path (with caps, joins, miter limit, and optional SVG dash array) into a
/// clean filled outline `Path` free of self-intersections.
pub fn stroke_to_path(
    path: &Path,
    width: f64,
    cap: LineCap,
    join: LineJoin,
    miter_limit: f64,
    dash: Option<&[f64]>,
    tolerance: f64,
) -> Path {
    if width <= 0.0 || !width.is_finite() || path.is_empty() {
        return Path::new();
    }

    let half_w = width * 0.5;
    let tol = tolerance.max(1e-4);
    let ml = miter_limit.max(1.0);

    let flat = path.flatten(tol);
    let stroked_subpaths = match dash {
        Some(pattern) => apply_dash_pattern(&flat, pattern),
        None => flat,
    };

    let mut pieces: Vec<Vec<Point>> = Vec::new();
    for sp in &stroked_subpaths {
        build_stroke_pieces(sp, half_w, cap, join, ml, tol, &mut pieces);
    }

    union_polygon_rings(&pieces)
}

/// Fast O(N) stroke expansion returning consistently-oriented closed stroke pieces suitable for
/// `FillRule::NonZero` rasterization without running planar boolean union.
pub fn stroke_to_nonzero_path(
    path: &Path,
    width: f64,
    cap: LineCap,
    join: LineJoin,
    miter_limit: f64,
    dash: Option<&[f64]>,
    tolerance: f64,
) -> Path {
    if width <= 0.0 || !width.is_finite() || path.is_empty() {
        return Path::new();
    }

    let half_w = width * 0.5;
    let tol = tolerance.max(1e-4);
    let ml = miter_limit.max(1.0);

    let flat = path.flatten(tol);
    let stroked_subpaths = match dash {
        Some(pattern) => apply_dash_pattern(&flat, pattern),
        None => flat,
    };

    let mut pieces: Vec<Vec<Point>> = Vec::new();
    for sp in &stroked_subpaths {
        build_stroke_pieces(sp, half_w, cap, join, ml, tol, &mut pieces);
    }

    let mut out = Path::new();
    for mut ring in pieces {
        if ring.len() < 3 {
            continue;
        }
        // Guarantee consistent positive signed area so overlapping pieces sum to winding >= 1.
        let mut area2 = 0.0;
        let n = ring.len();
        for i in 0..n {
            let a = ring[i];
            let b = ring[(i + 1) % n];
            area2 += a.x * b.y - b.x * a.y;
        }
        if area2.abs() <= 1e-12 {
            continue;
        }
        if area2 < 0.0 {
            ring.reverse();
        }
        out.move_to(ring[0]);
        for &pt in &ring[1..] {
            out.line_to(pt);
        }
        out.close();
    }
    out
}

/// Offsets a path outward (`delta > 0`) or inward (`delta < 0`).
///
/// For closed paths, computes the exact Minkowski outset (`Union(P, stroke(∂P, 2*delta))`) or
/// inset (`Difference(P, stroke(∂P, 2*|delta|))`), cleanly removing all self-intersections,
/// inverted corners, and collapsed bridges.
pub fn offset_path(
    path: &Path,
    delta: f64,
    join: LineJoin,
    miter_limit: f64,
    tolerance: f64,
) -> Path {
    if delta.abs() <= 1e-12 || !delta.is_finite() || path.is_empty() {
        return path.clone();
    }

    let tol = tolerance.max(1e-4);
    let subpaths = path.flatten(tol);
    let mut closed_sps = Vec::new();
    let mut open_sps = Vec::new();

    for sp in subpaths {
        if sp.closed && sp.points.len() >= 3 {
            closed_sps.push(sp);
        } else if sp.points.len() >= 2 {
            open_sps.push(sp);
        }
    }

    let mut result = Path::new();

    if !closed_sps.is_empty() {
        let closed_path = Path::from_subpaths(&closed_sps);
        let band = stroke_to_path(
            &closed_path,
            delta.abs() * 2.0,
            LineCap::Butt,
            join,
            miter_limit,
            None,
            tol,
        );
        let op = if delta > 0.0 {
            BoolOp::Union
        } else {
            BoolOp::Difference
        };
        result.append(&boolean_op(&closed_path, &band, op, tol));
    }

    for sp in &open_sps {
        let shifted = offset_open_polyline(&sp.points, delta, join, miter_limit.max(1.0), tol);
        if shifted.len() >= 2 {
            result.append(&Path::from_subpaths(&[Subpath::new(shifted, false)]));
        }
    }

    result
}

fn offset_open_polyline(
    pts: &[Point],
    delta: f64,
    join: LineJoin,
    miter_limit: f64,
    tol: f64,
) -> Vec<Point> {
    let n = pts.len();
    if n < 2 {
        return pts.to_vec();
    }
    // Positive delta shifts along outward (-perp) normal, consistent with CW closed shapes.
    let mut segs: Vec<(Point, Point, Point)> = Vec::new();
    for i in 0..(n - 1) {
        let d = pts[i + 1] - pts[i];
        if d.len() <= 1e-12 {
            continue;
        }
        let u = d.normalize();
        let off = -u.perp() * delta;
        segs.push((pts[i] + off, pts[i + 1] + off, u));
    }
    if segs.is_empty() {
        return Vec::new();
    }

    let mut out = vec![segs[0].0];
    for i in 0..(segs.len() - 1) {
        let (_a0, a1, u1) = segs[i];
        let (b0, _b1, u2) = segs[i + 1];
        let pivot = pts[i + 1];
        let cross = u1.cross(u2);
        let turning_outside = cross * delta > 0.0;

        if a1.dist(b0) <= 1e-9 {
            out.push(a1);
        } else if !turning_outside {
            // Inside turn: intersect offset lines
            if cross.abs() > 1e-10 {
                let s = (b0 - a1).cross(u2) / cross;
                out.push(a1 + u1 * s);
            } else {
                out.push(a1);
                out.push(b0);
            }
        } else {
            match join {
                LineJoin::Bevel => {
                    out.push(a1);
                    out.push(b0);
                }
                LineJoin::Miter => {
                    if cross.abs() > 1e-10 {
                        let s = (b0 - a1).cross(u2) / cross;
                        let mp = a1 + u1 * s;
                        if mp.dist(pivot) <= miter_limit * delta.abs() {
                            out.push(mp);
                        } else {
                            out.push(a1);
                            out.push(b0);
                        }
                    } else {
                        out.push(a1);
                        out.push(b0);
                    }
                }
                LineJoin::Round => {
                    out.push(a1);
                    let r = delta.abs();
                    let a_start = (a1.y - pivot.y).atan2(a1.x - pivot.x);
                    let a_end = (b0.y - pivot.y).atan2(b0.x - pivot.x);
                    let mut sweep = a_end - a_start;
                    if delta > 0.0 {
                        if sweep < 0.0 {
                            sweep += TAU;
                        }
                    } else if sweep > 0.0 {
                        sweep -= TAU;
                    }
                    let steps = arc_steps(r, sweep.abs(), tol);
                    for k in 1..steps {
                        let ang = a_start + sweep * (k as f64 / steps as f64);
                        out.push(Point::new(pivot.x + r * ang.cos(), pivot.y + r * ang.sin()));
                    }
                    out.push(b0);
                }
            }
        }
    }
    out.push(segs.last().unwrap().1);
    out
}

fn apply_dash_pattern(subpaths: &[Subpath], pattern: &[f64]) -> Vec<Subpath> {
    if pattern.is_empty() || pattern.iter().any(|&v| !v.is_finite() || v < 0.0) {
        return subpaths.to_vec();
    }
    let mut pat: Vec<f64> = pattern.to_vec();
    if pat.len() % 2 == 1 {
        pat.extend_from_slice(pattern);
    }
    let sum: f64 = pat.iter().sum();
    if sum <= 1e-9 {
        return subpaths.to_vec();
    }

    let mut out = Vec::new();
    for sp in subpaths {
        if sp.points.len() < 2 {
            out.push(sp.clone());
            continue;
        }
        let mut pts = sp.points.clone();
        if sp.closed {
            pts.push(sp.points[0]);
        }

        let mut pat_idx = 0usize;
        let mut drawing = true;
        let mut rem = pat[0];
        let mut current: Vec<Point> = Vec::new();
        if drawing {
            current.push(pts[0]);
        }

        for seg in pts.windows(2) {
            let mut a = seg[0];
            let b = seg[1];
            let mut seg_len = a.dist(b);
            if seg_len <= 1e-12 {
                continue;
            }
            let dir = (b - a) / seg_len;

            while seg_len > 1e-12 {
                if rem <= 1e-12 {
                    if drawing && current.len() >= 2 {
                        out.push(Subpath::new(std::mem::take(&mut current), false));
                    } else {
                        current.clear();
                    }
                    pat_idx = (pat_idx + 1) % pat.len();
                    drawing = pat_idx.is_multiple_of(2);
                    rem = pat[pat_idx];
                    if drawing {
                        current.push(a);
                    }
                    continue;
                }

                let step = seg_len.min(rem);
                let next_pt = if step >= seg_len - 1e-12 {
                    b
                } else {
                    a + dir * step
                };
                if drawing {
                    if current.is_empty() {
                        current.push(a);
                    }
                    current.push(next_pt);
                }
                a = next_pt;
                seg_len -= step;
                rem -= step;

                if rem <= 1e-12 {
                    if drawing && current.len() >= 2 {
                        out.push(Subpath::new(std::mem::take(&mut current), false));
                    } else {
                        current.clear();
                    }
                    pat_idx = (pat_idx + 1) % pat.len();
                    drawing = pat_idx.is_multiple_of(2);
                    rem = pat[pat_idx];
                    if drawing && seg_len > 1e-12 {
                        current.push(a);
                    }
                }
            }
        }
        if drawing && current.len() >= 2 {
            out.push(Subpath::new(current, false));
        }
    }
    out
}

fn build_stroke_pieces(
    sp: &Subpath,
    half_w: f64,
    cap: LineCap,
    join: LineJoin,
    miter_limit: f64,
    tol: f64,
    pieces: &mut Vec<Vec<Point>>,
) {
    // Filter out consecutive duplicate points
    let mut pts: Vec<Point> = Vec::with_capacity(sp.points.len());
    for &p in &sp.points {
        if pts.last().is_none_or(|&last| last.dist(p) > 1e-12) {
            pts.push(p);
        }
    }
    if sp.closed && pts.len() > 1 && pts[0].dist(*pts.last().unwrap()) <= 1e-12 {
        pts.pop();
    }

    if pts.is_empty() {
        return;
    }

    // Degenerate zero-length / single-point subpath
    if pts.len() == 1 {
        let p = pts[0];
        match cap {
            LineCap::Butt => {}
            LineCap::Square => {
                pieces.push(vec![
                    Point::new(p.x - half_w, p.y - half_w),
                    Point::new(p.x + half_w, p.y - half_w),
                    Point::new(p.x + half_w, p.y + half_w),
                    Point::new(p.x - half_w, p.y + half_w),
                ]);
            }
            LineCap::Round => {
                pieces.push(circle_polygon(p, half_w, tol));
            }
        }
        return;
    }

    let n = pts.len();
    let n_segs = if sp.closed { n } else { n - 1 };

    // 1. Segment rectangles (positive winding)
    for i in 0..n_segs {
        let p0 = pts[i];
        let p1 = pts[(i + 1) % n];
        let d = (p1 - p0).normalize();
        let norm = d.perp() * half_w;
        pieces.push(vec![p0 - norm, p1 - norm, p1 + norm, p0 + norm]);
    }

    // 2. Corner joins
    let join_count = if sp.closed { n } else { n.saturating_sub(2) };
    for j in 0..join_count {
        let idx = if sp.closed { j } else { j + 1 };
        let prev = pts[(idx + n - 1) % n];
        let curr = pts[idx];
        let next = pts[(idx + 1) % n];
        add_join_piece(prev, curr, next, half_w, join, miter_limit, tol, pieces);
    }

    // 3. Caps for open subpaths
    if !sp.closed {
        let d_start = (pts[1] - pts[0]).normalize();
        let d_end = (pts[n - 1] - pts[n - 2]).normalize();
        add_cap_piece(pts[0], -d_start, half_w, cap, tol, pieces);
        add_cap_piece(pts[n - 1], d_end, half_w, cap, tol, pieces);
    }
}

#[allow(clippy::too_many_arguments)]
fn add_join_piece(
    prev: Point,
    curr: Point,
    next: Point,
    half_w: f64,
    join: LineJoin,
    miter_limit: f64,
    tol: f64,
    pieces: &mut Vec<Vec<Point>>,
) {
    let d1 = (curr - prev).normalize();
    let d2 = (next - curr).normalize();
    let cross = d1.cross(d2);
    let dot = d1.dot(d2);

    // Nearly collinear straight continuation
    if cross.abs() <= 1e-10 && dot >= 0.0 {
        return;
    }

    // 180-degree hairpin reversal
    if cross.abs() <= 1e-10 && dot < 0.0 {
        if join == LineJoin::Round {
            add_cap_piece(curr, d1, half_w, LineCap::Round, tol, pieces);
        }
        return;
    }

    let n1 = d1.perp();
    let n2 = d2.perp();
    // Outer offset points on the exterior side of the bend
    let (out1, out2, positive_turn) = if cross > 0.0 {
        (curr - n1 * half_w, curr - n2 * half_w, true)
    } else {
        (curr + n1 * half_w, curr + n2 * half_w, false)
    };

    match join {
        LineJoin::Bevel => {
            if positive_turn {
                pieces.push(vec![curr, out1, out2]);
            } else {
                pieces.push(vec![curr, out2, out1]);
            }
        }
        LineJoin::Miter => {
            let s = (out2 - out1).cross(d2) / cross;
            let miter_pt = out1 + d1 * s;
            if miter_pt.dist(curr) <= miter_limit * half_w + 1e-9 {
                if positive_turn {
                    pieces.push(vec![curr, out1, miter_pt, out2]);
                } else {
                    pieces.push(vec![curr, out2, miter_pt, out1]);
                }
            } else if positive_turn {
                pieces.push(vec![curr, out1, out2]);
            } else {
                pieces.push(vec![curr, out2, out1]);
            }
        }
        LineJoin::Round => {
            let (start_pt, end_pt) = if positive_turn {
                (out1, out2)
            } else {
                (out2, out1)
            };
            let a1 = (start_pt.y - curr.y).atan2(start_pt.x - curr.x);
            let a2 = (end_pt.y - curr.y).atan2(end_pt.x - curr.x);
            let mut sweep = (a2 - a1).rem_euclid(TAU);
            if sweep <= 1e-12 {
                return;
            }
            if sweep > PI + 1e-6 {
                sweep = TAU - sweep;
            }
            let steps = arc_steps(half_w, sweep, tol);
            let mut fan = Vec::with_capacity(steps + 2);
            fan.push(curr);
            fan.push(start_pt);
            for k in 1..steps {
                let ang = a1 + sweep * (k as f64 / steps as f64);
                fan.push(Point::new(
                    curr.x + half_w * ang.cos(),
                    curr.y + half_w * ang.sin(),
                ));
            }
            fan.push(end_pt);
            pieces.push(fan);
        }
    }
}

fn add_cap_piece(
    p: Point,
    outward_dir: Point,
    half_w: f64,
    cap: LineCap,
    tol: f64,
    pieces: &mut Vec<Vec<Point>>,
) {
    let norm = outward_dir.perp() * half_w;
    match cap {
        LineCap::Butt => {}
        LineCap::Square => {
            let ext = p + outward_dir * half_w;
            // Positive-winding rectangle extending outward from p
            pieces.push(vec![p - norm, ext - norm, ext + norm, p + norm]);
        }
        LineCap::Round => {
            // Semicircle from p - norm sweeping through p + outward_dir * half_w to p + norm
            let a_start = (-norm.y).atan2(-norm.x);
            let steps = arc_steps(half_w, PI, tol);
            let mut fan = Vec::with_capacity(steps + 2);
            fan.push(p - norm);
            for k in 1..steps {
                let ang = a_start + PI * (k as f64 / steps as f64);
                fan.push(Point::new(
                    p.x + half_w * ang.cos(),
                    p.y + half_w * ang.sin(),
                ));
            }
            fan.push(p + norm);
            pieces.push(fan);
        }
    }
}

fn circle_polygon(center: Point, r: f64, tol: f64) -> Vec<Point> {
    let steps = arc_steps(r, TAU, tol).max(8);
    (0..steps)
        .map(|k| {
            let ang = TAU * (k as f64 / steps as f64);
            Point::new(center.x + r * ang.cos(), center.y + r * ang.sin())
        })
        .collect()
}

fn arc_steps(radius: f64, sweep_rad: f64, tol: f64) -> usize {
    if radius <= tol {
        return 4;
    }
    let cos_half = (1.0 - (tol / radius).min(1.0)).clamp(-1.0, 1.0);
    let max_step = (2.0 * cos_half.acos()).max(0.05);
    ((sweep_rad / max_step).ceil() as usize).clamp(2, 64)
}

/// Inkscape Fillet LPE: rounds polygon corners with tangent circular-arc cubic Beziers.
pub fn fillet_corners(path: &Path, radius: f64) -> Path {
    if radius <= 1e-12 || !radius.is_finite() || path.is_empty() {
        return path.clone();
    }
    corner_lpe(path, CornerMode::Fillet(radius))
}

/// Inkscape Chamfer LPE: bevels polygon corners by `distance` along each adjacent edge.
pub fn chamfer_corners(path: &Path, distance: f64) -> Path {
    if distance <= 1e-12 || !distance.is_finite() || path.is_empty() {
        return path.clone();
    }
    corner_lpe(path, CornerMode::Chamfer(distance))
}

#[derive(Copy, Clone)]
enum CornerMode {
    Fillet(f64),
    Chamfer(f64),
}

fn corner_lpe(path: &Path, mode: CornerMode) -> Path {
    let mut out = Path::new();
    for sub in path.split_subpaths() {
        // Extract polyline subpath (preserving exact line vertices; flattening curves if present)
        let has_curves = sub
            .cmds
            .iter()
            .any(|c| matches!(c, PathCmd::QuadTo(..) | PathCmd::CubicTo(..)));
        let sps = if has_curves {
            sub.flatten(0.1)
        } else {
            sub.flatten(1e-6)
        };

        for sp in sps {
            let pts = sp.points;
            let n = pts.len();
            if n < 3 {
                out.append(&Path::from_subpaths(&[Subpath::new(pts, sp.closed)]));
                continue;
            }

            let n_edges = if sp.closed { n } else { n - 1 };
            let edge_lens: Vec<f64> = (0..n_edges)
                .map(|i| pts[i].dist(pts[(i + 1) % n]))
                .collect();

            // Compute desired cutback distance d[i] symmetrically for each corner
            let mut d = vec![0.0_f64; n];
            let mut thetas = vec![PI; n];
            for i in 0..n {
                if !sp.closed && (i == 0 || i == n - 1) {
                    continue;
                }
                let prev = pts[(i + n - 1) % n];
                let curr = pts[i];
                let next = pts[(i + 1) % n];
                let l_prev = curr.dist(prev);
                let l_next = curr.dist(next);
                if l_prev <= 1e-12 || l_next <= 1e-12 {
                    continue;
                }
                let u = (prev - curr) / l_prev;
                let v = (next - curr) / l_next;
                let theta = u.dot(v).clamp(-1.0, 1.0).acos();
                thetas[i] = theta;
                if theta <= 1e-4 || (PI - theta) <= 1e-4 {
                    continue;
                }
                let desired = match mode {
                    CornerMode::Fillet(r) => r / (0.5 * theta).tan(),
                    CornerMode::Chamfer(dist) => dist,
                };
                d[i] = desired.min(l_prev).min(l_next);
            }

            // Clamp adjacent corners sharing an edge simultaneously so cutbacks stay symmetric
            // and never overlap
            let mut clamped = d.clone();
            for (e, &elen) in edge_lens.iter().enumerate() {
                let i = e;
                let j = (e + 1) % n;
                let sum = d[i] + d[j];
                if sum > elen && sum > 1e-12 {
                    let scale = elen / sum;
                    clamped[i] = clamped[i].min(d[i] * scale);
                    clamped[j] = clamped[j].min(d[j] * scale);
                }
            }
            let d = clamped;

            // Emit filleted / chamfered commands
            let mut last_pt: Option<Point> = None;
            for i in 0..n {
                let curr = pts[i];
                if d[i] <= 1e-12 {
                    match last_pt {
                        None => out.move_to(curr),
                        Some(prev_emitted) if prev_emitted.dist(curr) > 1e-9 => out.line_to(curr),
                        Some(_) => {}
                    }
                    last_pt = Some(curr);
                    continue;
                }
                let prev = pts[(i + n - 1) % n];
                let next = pts[(i + 1) % n];
                let u = (prev - curr).normalize();
                let v = (next - curr).normalize();
                let t1 = curr + u * d[i];
                let t2 = curr + v * d[i];

                match last_pt {
                    None => out.move_to(t1),
                    Some(prev_emitted) if prev_emitted.dist(t1) > 1e-9 => out.line_to(t1),
                    Some(_) => {}
                }

                match mode {
                    CornerMode::Chamfer(_) => {
                        if t1.dist(t2) > 1e-9 {
                            out.line_to(t2);
                        }
                    }
                    CornerMode::Fillet(_) => {
                        let theta = thetas[i];
                        let r_eff = d[i] * (0.5 * theta).tan();
                        let sweep = PI - theta;
                        let k = (4.0 / 3.0) * (sweep * 0.25).tan() * r_eff;
                        let c1 = t1 - u * k;
                        let c2 = t2 - v * k;
                        out.cubic_to(c1, c2, t2);
                    }
                }
                last_pt = Some(t2);
            }

            if sp.closed && last_pt.is_some() {
                out.close();
            }
        }
    }
    out
}

/// Inkscape Mirror Symmetry LPE: reflects `path` across the line through `axis_p1` and `axis_p2`,
/// optionally fusing original and mirrored geometry via boolean union when `fuse` is `true`.
pub fn mirror_symmetry(path: &Path, axis_p1: Point, axis_p2: Point, fuse: bool) -> Path {
    let dir = axis_p2 - axis_p1;
    if dir.len_sq() <= 1e-24 || path.is_empty() {
        return path.clone();
    }
    let u = dir.normalize();
    let reflect_origin = Transform::new(
        2.0 * u.x * u.x - 1.0,
        2.0 * u.x * u.y,
        2.0 * u.x * u.y,
        2.0 * u.y * u.y - 1.0,
        0.0,
        0.0,
    );
    let reflect = Transform::translate(axis_p1.x, axis_p1.y)
        .concat(reflect_origin)
        .concat(Transform::translate(-axis_p1.x, -axis_p1.y));

    // Reflection flips winding orientation; reverse restores consistent positive winding.
    let mirrored = path.transform(reflect).reverse();

    if fuse {
        boolean_op(path, &mirrored, BoolOp::Union, 1e-3)
    } else {
        let mut combined = path.clone();
        combined.append(&mirrored);
        combined
    }
}

/// Inkscape PowerStroke LPE: expands `path` into a variable-width stroke outline where `widths`
/// gives `(t, width)` control nodes along normalized arc-length `t ∈ [0, 1]`.
pub fn powerstroke(path: &Path, widths: &[(f64, f64)], tolerance: f64) -> Path {
    if path.is_empty() || widths.is_empty() {
        return Path::new();
    }

    let mut nodes: Vec<(f64, f64)> = widths
        .iter()
        .copied()
        .filter(|&(t, w)| t.is_finite() && w.is_finite())
        .map(|(t, w)| (t.clamp(0.0, 1.0), w.max(0.0)))
        .collect();
    if nodes.is_empty() {
        return Path::new();
    }
    nodes.sort_by(|a, b| a.0.total_cmp(&b.0));

    let tol = tolerance.max(1e-4);
    let flat = path.flatten(tol);
    let mut out = Path::new();

    for sp in &flat {
        if sp.points.len() < 2 {
            continue;
        }
        let samples = resample_for_powerstroke(sp, &nodes);
        if samples.len() < 2 {
            continue;
        }

        let n = samples.len();
        let mut left = Vec::with_capacity(n);
        let mut right = Vec::with_capacity(n);

        for i in 0..n {
            let (p, t) = samples[i];
            let hw = eval_width(&nodes, t) * 0.5;
            let normal = vertex_normal(&samples, i, sp.closed);
            left.push(p + normal * hw);
            right.push(p - normal * hw);
        }

        if sp.closed {
            // Emit outer and inner rings with opposite winding
            let mut outer = left;
            let mut inner = right;
            inner.reverse();
            let sp_outer = Subpath::new(outer.clone(), true);
            let sp_inner = Subpath::new(inner.clone(), true);
            // Ensure outer has larger abs area and positive sign, inner negative sign
            if sp_outer.signed_area().abs() < sp_inner.signed_area().abs() {
                std::mem::swap(&mut outer, &mut inner);
            }
            if Subpath::new(outer.clone(), true).signed_area() < 0.0 {
                outer.reverse();
            }
            if Subpath::new(inner.clone(), true).signed_area() > 0.0 {
                inner.reverse();
            }
            out.append(&Path::from_subpaths(&[
                Subpath::new(outer, true),
                Subpath::new(inner, true),
            ]));
        } else {
            let mut outline = Vec::with_capacity(n * 2);
            for &p in &left {
                if outline
                    .last()
                    .is_none_or(|&last: &Point| last.dist(p) > 1e-9)
                {
                    outline.push(p);
                }
            }
            for &p in right.iter().rev() {
                if outline
                    .last()
                    .is_none_or(|&last: &Point| last.dist(p) > 1e-9)
                {
                    outline.push(p);
                }
            }
            while outline.len() > 1 && outline[0].dist(*outline.last().unwrap()) <= 1e-9 {
                outline.pop();
            }
            if outline.len() >= 3 {
                if Subpath::new(outline.clone(), true).signed_area() < 0.0 {
                    outline.reverse();
                }
                out.append(&Path::from_subpaths(&[Subpath::new(outline, true)]));
            }
        }
    }

    out
}

fn eval_width(nodes: &[(f64, f64)], t: f64) -> f64 {
    if t <= nodes[0].0 {
        return nodes[0].1;
    }
    let last = *nodes.last().unwrap();
    if t >= last.0 {
        return last.1;
    }
    for win in nodes.windows(2) {
        let (t0, w0) = win[0];
        let (t1, w1) = win[1];
        if t >= t0 && t <= t1 {
            let dt = t1 - t0;
            if dt <= 1e-12 {
                return 0.5 * (w0 + w1);
            }
            let frac = (t - t0) / dt;
            return w0 + (w1 - w0) * frac;
        }
    }
    last.1
}

/// Inserts vertices at every normalized `t` node in `widths` so even a 2-point line captures
/// all width peaks accurately.
fn resample_for_powerstroke(sp: &Subpath, nodes: &[(f64, f64)]) -> Vec<(Point, f64)> {
    let mut raw = sp.points.clone();
    if sp.closed {
        raw.push(sp.points[0]);
    }

    let mut cum = Vec::with_capacity(raw.len());
    cum.push(0.0);
    for w in raw.windows(2) {
        cum.push(*cum.last().unwrap() + w[0].dist(w[1]));
    }
    let total = *cum.last().unwrap();
    if total <= 1e-12 {
        return Vec::new();
    }

    // Collect all original normalized t values plus all width control node t values
    let mut ts: Vec<f64> = cum.iter().map(|&d| d / total).collect();
    for &(nt, _) in nodes {
        if nt > 1e-9 && nt < 1.0 - 1e-9 {
            ts.push(nt);
        }
    }
    ts.sort_by(f64::total_cmp);

    let mut uniq_ts: Vec<f64> = Vec::with_capacity(ts.len());
    for t in ts {
        if uniq_ts.last().is_none_or(|&prev| (t - prev).abs() > 1e-7) {
            uniq_ts.push(t);
        }
    }

    // For closed subpaths, drop the final t = 1.0 duplicate of t = 0.0
    if sp.closed && uniq_ts.len() > 1 && (1.0 - *uniq_ts.last().unwrap()).abs() <= 1e-7 {
        uniq_ts.pop();
    }

    uniq_ts
        .into_iter()
        .map(|t| (sample_polyline_at(&raw, &cum, t * total), t))
        .collect()
}

fn sample_polyline_at(pts: &[Point], cum: &[f64], dist: f64) -> Point {
    if dist <= 0.0 {
        return pts[0];
    }
    let last_idx = pts.len() - 1;
    if dist >= cum[last_idx] {
        return pts[last_idx];
    }
    let idx = match cum.binary_search_by(|d| d.total_cmp(&dist)) {
        Ok(i) => return pts[i],
        Err(i) => i.saturating_sub(1),
    };
    let seg_len = cum[idx + 1] - cum[idx];
    if seg_len <= 1e-12 {
        pts[idx]
    } else {
        pts[idx].lerp(pts[idx + 1], (dist - cum[idx]) / seg_len)
    }
}

fn vertex_normal(samples: &[(Point, f64)], i: usize, closed: bool) -> Point {
    let n = samples.len();
    let prev = if i > 0 {
        Some(samples[i - 1].0)
    } else if closed {
        Some(samples[n - 1].0)
    } else {
        None
    };
    let next = if i + 1 < n {
        Some(samples[i + 1].0)
    } else if closed {
        Some(samples[0].0)
    } else {
        None
    };
    let curr = samples[i].0;

    match (prev, next) {
        (Some(a), Some(b)) => {
            let n1 = (curr - a).normalize().perp();
            let n2 = (b - curr).normalize().perp();
            let avg = n1 + n2;
            if avg.len() <= 1e-9 {
                n1
            } else {
                avg.normalize()
            }
        }
        (None, Some(b)) => (b - curr).normalize().perp(),
        (Some(a), None) => (curr - a).normalize().perp(),
        (None, None) => Point::new(0.0, 1.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{circle_path, line_path, polygon_path, rect_path, Rect};

    #[test]
    fn simplify_removes_redundant_points() {
        // Dense collinear points along a rectangle
        let mut pts = Vec::new();
        for i in 0..=20 {
            pts.push(Point::new(i as f64, 0.0));
        }
        for i in 1..=20 {
            pts.push(Point::new(20.0, i as f64));
        }
        for i in (0..20).rev() {
            pts.push(Point::new(i as f64, 20.0));
        }
        for i in (1..20).rev() {
            pts.push(Point::new(0.0, i as f64));
        }
        let dense = polygon_path(&pts, true);
        let simp = simplify_path(&dense, 0.05);
        assert_eq!(simp.flatten(0.01)[0].points.len(), 4);
        assert!((simp.area() - 400.0).abs() < 1e-6);
    }

    #[test]
    fn offset_outset_and_inset() {
        let sq = rect_path(0.0, 0.0, 10.0, 10.0, 0.0, 0.0);

        // Outset +2 with Miter join -> [-2, 12] x [-2, 12], area = 196
        let out_m = offset_path(&sq, 2.0, LineJoin::Miter, 4.0, 0.05);
        assert!((out_m.area() - 196.0).abs() < 1e-3);
        assert!(out_m
            .bbox()
            .approx_eq(Rect::new(-2.0, -2.0, 12.0, 12.0), 1e-3));

        // Outset +2 with Round join -> 100 + 4*20 + PI*4 ≈ 192.566
        let out_r = offset_path(&sq, 2.0, LineJoin::Round, 4.0, 0.05);
        assert!((out_r.area() - (180.0 + PI * 4.0)).abs() < 1.0);

        // Outset +2 with Bevel join -> 100 + 80 + 4*(0.5*2*2) = 188
        let out_b = offset_path(&sq, 2.0, LineJoin::Bevel, 4.0, 0.05);
        assert!((out_b.area() - 188.0).abs() < 1e-3);

        // Inset -2 -> [2, 8] x [2, 8], area = 36
        let ins = offset_path(&sq, -2.0, LineJoin::Miter, 4.0, 0.05);
        assert!((ins.area() - 36.0).abs() < 1e-3);
        assert!(ins.bbox().approx_eq(Rect::new(2.0, 2.0, 8.0, 8.0), 1e-3));

        // Over-inset -6 vanishes cleanly instead of inverting!
        let gone = offset_path(&sq, -6.0, LineJoin::Miter, 4.0, 0.05);
        assert!(gone.is_empty());

        // Concave L-shape outset cleans up self-intersection with no hole artifacts
        let l_shape = polygon_path(
            &[
                Point::new(0.0, 0.0),
                Point::new(20.0, 0.0),
                Point::new(20.0, 10.0),
                Point::new(10.0, 10.0),
                Point::new(10.0, 20.0),
                Point::new(0.0, 20.0),
            ],
            true,
        );
        let l_out = offset_path(&l_shape, 2.0, LineJoin::Miter, 4.0, 0.05);
        assert_eq!(l_out.split_subpaths().len(), 1);
        assert!(l_out.area() > l_shape.area());
    }

    #[test]
    fn stroke_to_path_caps_joins_and_dashes() {
        let line = line_path(0.0, 0.0, 20.0, 0.0);

        // Butt cap: 20 x 4 = 80
        let s_butt = stroke_to_path(&line, 4.0, LineCap::Butt, LineJoin::Miter, 4.0, None, 0.05);
        assert!((s_butt.area() - 80.0).abs() < 1e-4);
        assert!(s_butt
            .bbox()
            .approx_eq(Rect::new(0.0, -2.0, 20.0, 2.0), 1e-4));

        // Square cap: 24 x 4 = 96
        let s_sq = stroke_to_path(
            &line,
            4.0,
            LineCap::Square,
            LineJoin::Miter,
            4.0,
            None,
            0.05,
        );
        assert!((s_sq.area() - 96.0).abs() < 1e-4);
        assert!(s_sq
            .bbox()
            .approx_eq(Rect::new(-2.0, -2.0, 22.0, 2.0), 1e-4));

        // Round cap: 80 + PI * 4 ≈ 92.566
        let s_rnd = stroke_to_path(&line, 4.0, LineCap::Round, LineJoin::Miter, 4.0, None, 0.05);
        assert!((s_rnd.area() - (80.0 + PI * 4.0)).abs() < 0.6);

        // Dashed stroke: [5, 5] on length 20 -> two dashes of length 5 -> 2 * (5 * 4) = 40
        let s_dash = stroke_to_path(
            &line,
            4.0,
            LineCap::Butt,
            LineJoin::Miter,
            4.0,
            Some(&[5.0, 5.0]),
            0.05,
        );
        assert_eq!(s_dash.split_subpaths().len(), 2);
        assert!((s_dash.area() - 40.0).abs() < 1e-4);

        // Closed square stroke width 2 -> outer 12x12 (144) minus inner 8x8 (64) = 80
        let sq = rect_path(0.0, 0.0, 10.0, 10.0, 0.0, 0.0);
        let s_ring = stroke_to_path(&sq, 2.0, LineCap::Butt, LineJoin::Miter, 4.0, None, 0.05);
        assert_eq!(s_ring.split_subpaths().len(), 2);
        assert!((s_ring.area() - 80.0).abs() < 1e-3);
    }

    #[test]
    fn fillet_and_chamfer_corners() {
        let sq = rect_path(0.0, 0.0, 100.0, 100.0, 0.0, 0.0);

        let filleted = fillet_corners(&sq, 10.0);
        assert!(filleted
            .bbox()
            .approx_eq(Rect::new(0.0, 0.0, 100.0, 100.0), 1e-6));
        let expected_fillet_area = 10_000.0 - (4.0 - PI) * 100.0;
        assert!((filleted.area() - expected_fillet_area).abs() < 0.5);

        let chamfered = chamfer_corners(&sq, 10.0);
        // Each corner loses a 10x10/2 = 50 right triangle -> 10000 - 200 = 9800
        assert!((chamfered.area() - 9800.0).abs() < 1e-6);
        assert_eq!(chamfered.flatten(0.1)[0].points.len(), 8);
    }

    #[test]
    fn mirror_symmetry_fused_and_unfused() {
        let half = rect_path(0.0, 0.0, 10.0, 20.0, 0.0, 0.0);
        let p1 = Point::new(10.0, 0.0);
        let p2 = Point::new(10.0, 20.0);

        let unfused = mirror_symmetry(&half, p1, p2, false);
        assert_eq!(unfused.split_subpaths().len(), 2);
        assert!((unfused.area() - 400.0).abs() < 1e-6);

        let fused = mirror_symmetry(&half, p1, p2, true);
        assert_eq!(fused.split_subpaths().len(), 1);
        assert!((fused.area() - 400.0).abs() < 1e-5);
        assert!(fused
            .bbox()
            .approx_eq(Rect::new(0.0, 0.0, 20.0, 20.0), 1e-5));
    }

    #[test]
    fn powerstroke_variable_width() {
        // Tapered diamond stroke on a horizontal line of length 100: width 0 -> 20 -> 0
        // Area of diamond = 0.5 * 100 * 20 = 1000
        let line = line_path(0.0, 0.0, 100.0, 0.0);
        let ps = powerstroke(&line, &[(0.0, 0.0), (0.5, 20.0), (1.0, 0.0)], 0.5);
        assert!((ps.area() - 1000.0).abs() < 1e-5);
        assert!(ps
            .bbox()
            .approx_eq(Rect::new(0.0, -10.0, 100.0, 10.0), 1e-5));

        // Closed circle powerstroke with uniform width 4 -> ring area ≈ 2*PI*20*4 ≈ 502.6
        let c = circle_path(0.0, 0.0, 20.0);
        let ps_c = powerstroke(&c, &[(0.0, 4.0), (1.0, 4.0)], 0.1);
        assert_eq!(ps_c.split_subpaths().len(), 2);
        assert!((ps_c.area() - 2.0 * PI * 20.0 * 4.0).abs() < 5.0);
    }

    #[test]
    fn offset_dumbbell_splits_and_ring_with_hole() {
        // Two 10x10 squares linked by a 2-unit narrow bridge
        let left = rect_path(0.0, 0.0, 10.0, 10.0, 0.0, 0.0);
        let bridge = rect_path(9.0, 4.0, 12.0, 2.0, 0.0, 0.0);
        let right = rect_path(20.0, 0.0, 10.0, 10.0, 0.0, 0.0);
        let dumbbell = boolean_op(
            &boolean_op(&left, &bridge, BoolOp::Union, 0.01),
            &right,
            BoolOp::Union,
            0.01,
        );
        // Insetting by -2 destroys the 2-wide bridge and leaves two clean 6x6 squares (area 72)
        let split = offset_path(&dumbbell, -2.0, LineJoin::Miter, 4.0, 0.05);
        assert_eq!(split.split_subpaths().len(), 2);
        assert!((split.area() - 72.0).abs() < 1e-2);

        // Ring (20x20 minus 10x10 hole): inset by -1 shrinks outer to 18x18 (324) and enlarges hole to 12x12 (144) -> 180
        let ring = boolean_op(
            &rect_path(0.0, 0.0, 20.0, 20.0, 0.0, 0.0),
            &rect_path(5.0, 5.0, 10.0, 10.0, 0.0, 0.0),
            BoolOp::Difference,
            0.01,
        );
        let ring_in = offset_path(&ring, -1.0, LineJoin::Miter, 4.0, 0.05);
        assert_eq!(ring_in.split_subpaths().len(), 2);
        assert!((ring_in.area() - 180.0).abs() < 1e-2);
    }

    #[test]
    fn stroke_miter_limit_figure8_and_odd_dash() {
        // Sharp acute V-corner: tip at (0, 0), legs to (20, 2) and (20, -2)
        let v = polygon_path(
            &[
                Point::new(20.0, 2.0),
                Point::new(0.0, 0.0),
                Point::new(20.0, -2.0),
            ],
            false,
        );
        let clipped = stroke_to_path(&v, 2.0, LineCap::Butt, LineJoin::Miter, 2.0, None, 0.05);
        let pointy = stroke_to_path(&v, 2.0, LineCap::Butt, LineJoin::Miter, 20.0, None, 0.05);
        assert!(pointy.bbox().min_x < clipped.bbox().min_x - 2.0);

        // Self-intersecting X-crossing stroked cleanly
        let cross = polygon_path(
            &[
                Point::new(0.0, 0.0),
                Point::new(20.0, 20.0),
                Point::new(20.0, 0.0),
                Point::new(0.0, 20.0),
            ],
            false,
        );
        let s_cross = stroke_to_path(
            &cross,
            2.0,
            LineCap::Round,
            LineJoin::Round,
            4.0,
            None,
            0.05,
        );
        assert!(s_cross.area() > 0.0);

        // Odd-length dash array [4.0] repeats as [4.0, 4.0] on length 16 -> two 4-unit dashes
        let l = line_path(0.0, 0.0, 16.0, 0.0);
        let odd_dash = stroke_to_path(
            &l,
            2.0,
            LineCap::Butt,
            LineJoin::Miter,
            4.0,
            Some(&[4.0]),
            0.05,
        );
        assert_eq!(odd_dash.split_subpaths().len(), 2);
        assert!((odd_dash.area() - 16.0).abs() < 1e-4);
    }

    #[test]
    fn fillet_chamfer_extreme_clamping_and_open_polyline() {
        // Huge radius on 10x10 square clamps cleanly to radius 5 -> circle of radius 5 (area ≈ 78.54)
        let sq = rect_path(0.0, 0.0, 10.0, 10.0, 0.0, 0.0);
        let max_fillet = fillet_corners(&sq, 100.0);
        assert!((max_fillet.area() - PI * 25.0).abs() < 0.2);

        // Huge chamfer on 10x10 square clamps cleanly to distance 5 -> diamond of area 50
        let max_chamfer = chamfer_corners(&sq, 100.0);
        assert!((max_chamfer.area() - 50.0).abs() < 1e-6);

        // Open L-polyline keeps endpoints intact
        let open_l = polygon_path(
            &[
                Point::new(0.0, 0.0),
                Point::new(10.0, 0.0),
                Point::new(10.0, 10.0),
            ],
            false,
        );
        let ch = chamfer_corners(&open_l, 2.0);
        let pts = ch.flatten(0.01)[0].points.clone();
        assert_eq!(pts.len(), 4);
        assert!(pts[0].approx_eq(Point::new(0.0, 0.0), 1e-9));
        assert!(pts[1].approx_eq(Point::new(8.0, 0.0), 1e-9));
        assert!(pts[2].approx_eq(Point::new(10.0, 2.0), 1e-9));
        assert!(pts[3].approx_eq(Point::new(10.0, 10.0), 1e-9));

        // Diagonal mirror symmetry across y = x
        let r = rect_path(2.0, 0.0, 6.0, 2.0, 0.0, 0.0);
        let sym = mirror_symmetry(&r, Point::new(0.0, 0.0), Point::new(10.0, 10.0), false);
        assert!(sym.bbox().approx_eq(Rect::new(0.0, 0.0, 8.0, 8.0), 1e-6));
    }
}
