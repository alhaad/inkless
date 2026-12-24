//! Deterministic 2D planar arrangement and polygon boolean operations
//! (`Union`, `Difference`, `Intersection`, `Exclusion`).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::f64::consts::TAU;

use crate::{Path, Point, Rect, Subpath};

/// Supported 2D boolean set operations on closed paths.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum BoolOp {
    /// Regions inside `A` or `B`.
    Union,
    /// Regions inside `A` and outside `B` (`A \ B`).
    Difference,
    /// Regions inside both `A` and `B` (`A ∩ B`).
    Intersection,
    /// Regions inside `A` or `B`, but not both (`A ⊕ B`).
    Exclusion,
}

/// Computes a 2D boolean operation between two paths using a deterministic planar arrangement.
///
/// Curved segments are flattened using `tolerance`. Multiple subpaths and holes are supported.
/// Output outer boundaries are consistently wound with positive signed area, and holes with
/// negative signed area.
pub fn boolean_op(a: &Path, b: &Path, op: BoolOp, tolerance: f64) -> Path {
    let tol = tolerance.max(1e-5);
    let rings_a = extract_rings(a, tol);
    let rings_b = extract_rings(b, tol);

    if rings_a.is_empty() && rings_b.is_empty() {
        return Path::new();
    }
    match op {
        BoolOp::Intersection if rings_a.is_empty() || rings_b.is_empty() => return Path::new(),
        BoolOp::Difference if rings_a.is_empty() => return Path::new(),
        _ => {}
    }

    let mut all_rings = Vec::with_capacity(rings_a.len() + rings_b.len());
    all_rings.extend(rings_a.iter().cloned());
    all_rings.extend(rings_b.iter().cloned());

    arrange_and_extract(&all_rings, |p| {
        let in_a = point_in_rings(p, &rings_a);
        let in_b = point_in_rings(p, &rings_b);
        match op {
            BoolOp::Union => in_a || in_b,
            BoolOp::Difference => in_a && !in_b,
            BoolOp::Intersection => in_a && in_b,
            BoolOp::Exclusion => in_a ^ in_b,
        }
    })
}

/// Computes the union of an arbitrary collection of polygon rings in a single planar arrangement
/// pass (nonzero winding rule). Used internally by stroke expansion and offset cleanup.
pub(crate) fn union_polygon_rings(raw_rings: &[Vec<Point>]) -> Path {
    let rings: Vec<Ring> = raw_rings
        .iter()
        .filter_map(|pts| Ring::from_points(pts))
        .collect();
    if rings.is_empty() {
        return Path::new();
    }
    arrange_and_extract(&rings, |p| point_in_rings(p, &rings))
}

#[derive(Clone, Debug)]
pub(crate) struct Ring {
    pub points: Vec<Point>,
    pub bbox: Rect,
}

impl Ring {
    fn from_points(raw: &[Point]) -> Option<Self> {
        let mut pts: Vec<Point> = Vec::with_capacity(raw.len());
        for &p in raw {
            if !p.x.is_finite() || !p.y.is_finite() {
                continue;
            }
            if pts.last().is_none_or(|&last| last.dist(p) > 1e-11) {
                pts.push(p);
            }
        }
        while pts.len() > 1 && pts[0].dist(*pts.last().unwrap()) <= 1e-11 {
            pts.pop();
        }
        if pts.len() < 3 {
            return None;
        }
        let mut bbox = Rect::empty();
        for &p in &pts {
            bbox.include_point(p);
        }
        Some(Ring { points: pts, bbox })
    }
}

fn extract_rings(path: &Path, tolerance: f64) -> Vec<Ring> {
    let subpaths = path.flatten(tolerance);
    let mut rings = Vec::new();
    for sp in subpaths {
        if sp.points.len() >= 3 {
            if let Some(ring) = Ring::from_points(&sp.points) {
                rings.push(ring);
            }
        }
    }
    rings
}

/// Exact nonzero winding number point-in-polygon test over a collection of rings.
pub(crate) fn point_in_rings(p: Point, rings: &[Ring]) -> bool {
    let mut winding: i32 = 0;
    for ring in rings {
        if !ring.bbox.contains_point(p) {
            continue;
        }
        let n = ring.points.len();
        for i in 0..n {
            let a = ring.points[i];
            let b = ring.points[(i + 1) % n];
            if a.y <= p.y {
                if b.y > p.y && (b - a).cross(p - a) > 0.0 {
                    winding += 1;
                }
            } else if b.y <= p.y && (b - a).cross(p - a) < 0.0 {
                winding -= 1;
            }
        }
    }
    winding != 0
}

#[derive(Copy, Clone)]
struct Seg {
    p0: Point,
    p1: Point,
    bbox: Rect,
}

impl Seg {
    fn new(p0: Point, p1: Point) -> Self {
        let mut bbox = Rect::empty();
        bbox.include_point(p0);
        bbox.include_point(p1);
        Self { p0, p1, bbox }
    }
}

struct VertexPool {
    verts: Vec<Point>,
    cell_size: f64,
    merge_eps: f64,
    grid: HashMap<(i64, i64), Vec<usize>>,
}

impl VertexPool {
    fn new(merge_eps: f64) -> Self {
        Self {
            verts: Vec::new(),
            cell_size: merge_eps * 4.0,
            merge_eps,
            grid: HashMap::new(),
        }
    }

    fn cell_of(&self, p: Point) -> (i64, i64) {
        (
            (p.x / self.cell_size).floor() as i64,
            (p.y / self.cell_size).floor() as i64,
        )
    }

    fn intern(&mut self, p: Point) -> usize {
        let (cx, cy) = self.cell_of(p);
        let mut best_id: Option<usize> = None;
        let mut best_d2 = self.merge_eps * self.merge_eps;

        for dx in -1..=1 {
            for dy in -1..=1 {
                if let Some(bucket) = self.grid.get(&(cx + dx, cy + dy)) {
                    for &id in bucket {
                        let d2 = self.verts[id].dist_sq(p);
                        if d2 <= best_d2 {
                            best_d2 = d2;
                            best_id = Some(id);
                        }
                    }
                }
            }
        }

        if let Some(id) = best_id {
            return id;
        }
        let id = self.verts.len();
        self.verts.push(p);
        self.grid.entry((cx, cy)).or_default().push(id);
        id
    }
}

fn arrange_and_extract<F>(all_rings: &[Ring], is_inside: F) -> Path
where
    F: Fn(Point) -> bool,
{
    if all_rings.is_empty() {
        return Path::new();
    }

    let mut total_bbox = Rect::empty();
    for r in all_rings {
        total_bbox = total_bbox.union(r.bbox);
    }
    if total_bbox.is_empty() {
        return Path::new();
    }

    let scale = total_bbox.width().max(total_bbox.height()).max(1.0);
    let snap_eps = (scale * 1e-9).max(1e-9);
    let merge_eps = (scale * 1e-8).max(1e-8);

    // 1. Collect all non-degenerate segments
    let mut segs: Vec<Seg> = Vec::new();
    for ring in all_rings {
        let n = ring.points.len();
        for i in 0..n {
            let p0 = ring.points[i];
            let p1 = ring.points[(i + 1) % n];
            if p0.dist(p1) > snap_eps {
                segs.push(Seg::new(p0, p1));
            }
        }
    }
    if segs.is_empty() {
        return Path::new();
    }

    // Sort segments by min_x for sweep-and-prune intersection search
    segs.sort_by(|a, b| a.bbox.min_x.total_cmp(&b.bbox.min_x));

    // 2. Find all pairwise segment-segment intersections (crossings, T-junctions, overlaps)
    let n_segs = segs.len();
    let mut splits: Vec<Vec<f64>> = vec![Vec::new(); n_segs];
    let pad = snap_eps * 4.0;

    for i in 0..n_segs {
        let si = segs[i];
        let (left, right) = splits.split_at_mut(i + 1);
        let splits_i = &mut left[i];
        for j in (i + 1)..n_segs {
            let sj = segs[j];
            if sj.bbox.min_x > si.bbox.max_x + pad {
                break;
            }
            if sj.bbox.max_y < si.bbox.min_y - pad || sj.bbox.min_y > si.bbox.max_y + pad {
                continue;
            }
            intersect_segments(si, sj, snap_eps, splits_i, &mut right[j - i - 1]);
        }
    }

    // 3. Split segments, snap/merge vertices, and deduplicate undirected edges
    let mut pool = VertexPool::new(merge_eps);
    let mut unique_edges: BTreeSet<(usize, usize)> = BTreeSet::new();

    for (i, seg) in segs.iter().enumerate() {
        let ts = &mut splits[i];
        ts.push(0.0);
        ts.push(1.0);
        ts.sort_by(f64::total_cmp);

        let mut prev_pt = seg.p0;
        let mut prev_v = pool.intern(prev_pt);

        for &t in ts.iter().skip(1) {
            let t_clamped = t.clamp(0.0, 1.0);
            let pt = if t_clamped >= 1.0 {
                seg.p1
            } else {
                seg.p0.lerp(seg.p1, t_clamped)
            };
            if pt.dist(prev_pt) <= snap_eps {
                continue;
            }
            let v = pool.intern(pt);
            if v != prev_v {
                let edge = if prev_v < v { (prev_v, v) } else { (v, prev_v) };
                unique_edges.insert(edge);
            }
            prev_pt = pt;
            prev_v = v;
        }
    }

    if unique_edges.is_empty() {
        return Path::new();
    }

    // 4. Build arrangement edges with AABBs for exact probe distance calculation
    let edge_list: Vec<(usize, usize)> = unique_edges.into_iter().collect();
    let arr_segs: Vec<Seg> = edge_list
        .iter()
        .map(|&(u, v)| Seg::new(pool.verts[u], pool.verts[v]))
        .collect();

    // Sort indices by min_x for fast nearest-segment lookup
    let mut arr_by_x: Vec<usize> = (0..arr_segs.len()).collect();
    arr_by_x.sort_by(|&a, &b| arr_segs[a].bbox.min_x.total_cmp(&arr_segs[b].bbox.min_x));

    // 5. Classify +perp and -perp sides of each arrangement edge
    let mut directed_edges: Vec<(usize, usize)> = Vec::new();
    for (e_idx, &(u, v)) in edge_list.iter().enumerate() {
        let p0 = pool.verts[u];
        let p1 = pool.verts[v];
        let dir = p1 - p0;
        let len = dir.len();
        if len <= snap_eps {
            continue;
        }
        let mid = p0.lerp(p1, 0.5);
        let perp = Point::new(-dir.y / len, dir.x / len);

        // Compute guaranteed safe probe distance strictly inside the disk avoiding all other edges
        let mut min_dist = (len * 0.25).min(scale * 0.05);
        for &k in &arr_by_x {
            if k == e_idx {
                continue;
            }
            let sk = arr_segs[k];
            if sk.bbox.min_x > mid.x + min_dist {
                break;
            }
            if sk.bbox.max_x < mid.x - min_dist
                || sk.bbox.max_y < mid.y - min_dist
                || sk.bbox.min_y > mid.y + min_dist
            {
                continue;
            }
            let d = dist_point_to_segment(mid, sk.p0, sk.p1);
            if d > 1e-13 && d < min_dist {
                min_dist = d;
            }
        }

        let probe = (0.4 * min_dist).max(1e-12 * scale);
        let p_pos = mid + perp * probe;
        let p_neg = mid - perp * probe;

        let pos_in = is_inside(p_pos);
        let neg_in = is_inside(p_neg);

        if pos_in && !neg_in {
            directed_edges.push((u, v));
        } else if !pos_in && neg_in {
            directed_edges.push((v, u));
        }
    }

    if directed_edges.is_empty() {
        return Path::new();
    }

    // 6. Stitch directed half-edges into simple boundary cycles
    let raw_cycles = stitch_cycles(&directed_edges, &pool.verts);

    // 7. Simplify collinear adjacent segments and filter degenerate rings
    let col_tol = (scale * 1e-7).max(1e-7);
    let min_area = 1e-11 * scale * scale;
    let mut subpaths = Vec::new();
    for cycle in raw_cycles {
        let simplified = simplify_collinear_ring(&cycle, col_tol, snap_eps);
        if simplified.len() >= 3 {
            let sp = Subpath::new(simplified, true);
            if sp.signed_area().abs() > min_area {
                subpaths.push(sp);
            }
        }
    }

    Path::from_subpaths(&subpaths)
}

fn intersect_segments(
    si: Seg,
    sj: Seg,
    eps: f64,
    splits_i: &mut Vec<f64>,
    splits_j: &mut Vec<f64>,
) {
    let da = si.p1 - si.p0;
    let db = sj.p1 - sj.p0;
    let la = da.len();
    let lb = db.len();
    if la <= eps || lb <= eps {
        return;
    }

    let denom = da.cross(db);
    let col_eps = 1e-11 * la * lb;

    if denom.abs() > col_eps {
        let w = sj.p0 - si.p0;
        let t = w.cross(db) / denom;
        let u = w.cross(da) / denom;
        let t_tol = (eps * 2.0) / la;
        let u_tol = (eps * 2.0) / lb;

        if t >= -t_tol && t <= 1.0 + t_tol && u >= -u_tol && u <= 1.0 + u_tol {
            let tc = t.clamp(0.0, 1.0);
            let uc = u.clamp(0.0, 1.0);
            if tc > t_tol && tc < 1.0 - t_tol {
                splits_i.push(tc);
            }
            if uc > u_tol && uc < 1.0 - u_tol {
                splits_j.push(uc);
            }
        }
    } else {
        // Parallel / collinear: check perpendicular distance and project endpoints
        let perp = (sj.p0 - si.p0).cross(da).abs() / la;
        if perp <= eps * 8.0 {
            let la2 = da.len_sq();
            let lb2 = db.len_sq();
            for p in [sj.p0, sj.p1] {
                let t = (p - si.p0).dot(da) / la2;
                if t > eps / la && t < 1.0 - eps / la {
                    splits_i.push(t);
                }
            }
            for p in [si.p0, si.p1] {
                let u = (p - sj.p0).dot(db) / lb2;
                if u > eps / lb && u < 1.0 - eps / lb {
                    splits_j.push(u);
                }
            }
        }
    }

    // Explicit endpoint-to-segment proximity check for near-parallel T-junctions
    let prox = eps * 2.0;
    for p in [sj.p0, sj.p1] {
        let t = (p - si.p0).dot(da) / da.len_sq();
        if t > eps / la && t < 1.0 - eps / la && p.dist(si.p0.lerp(si.p1, t)) <= prox {
            splits_i.push(t);
        }
    }
    for p in [si.p0, si.p1] {
        let u = (p - sj.p0).dot(db) / db.len_sq();
        if u > eps / lb && u < 1.0 - eps / lb && p.dist(sj.p0.lerp(sj.p1, u)) <= prox {
            splits_j.push(u);
        }
    }
}

fn dist_point_to_segment(p: Point, a: Point, b: Point) -> f64 {
    let ab = b - a;
    let l2 = ab.len_sq();
    if l2 <= 1e-24 {
        return p.dist(a);
    }
    let t = ((p - a).dot(ab) / l2).clamp(0.0, 1.0);
    p.dist(a + ab * t)
}

fn stitch_cycles(edges: &[(usize, usize)], verts: &[Point]) -> Vec<Vec<Point>> {
    // Build deterministic outgoing adjacency lists: vertex -> list of edge indices
    let mut outgoing: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (idx, &(u, _v)) in edges.iter().enumerate() {
        outgoing.entry(u).or_default().push(idx);
    }

    let mut used = vec![false; edges.len()];
    let mut cycles: Vec<Vec<Point>> = Vec::new();

    for start_idx in 0..edges.len() {
        if used[start_idx] {
            continue;
        }
        used[start_idx] = true;
        let (start_u, mut curr_v) = edges[start_idx];
        let mut prev_u = start_u;
        let mut ring_ids = vec![start_u];
        let mut closed = false;

        // Guard against infinite loops on malformed graphs
        let max_steps = edges.len() + 1;
        for _ in 0..max_steps {
            if curr_v == start_u {
                closed = true;
                break;
            }
            ring_ids.push(curr_v);

            let Some(cands) = outgoing.get(&curr_v) else {
                break;
            };

            // Choose the unused outgoing edge turning sharpest toward the +perp interior side:
            // smallest positive wrap(angle(prev_u - curr_v) - angle(next_v - curr_v)) in (0, TAU].
            let rev_vec = verts[prev_u] - verts[curr_v];
            let theta_rev = rev_vec.y.atan2(rev_vec.x);

            let mut best_edge: Option<usize> = None;
            let mut best_turn = f64::INFINITY;

            for &e_idx in cands {
                if used[e_idx] {
                    continue;
                }
                let next_v = edges[e_idx].1;
                let out_vec = verts[next_v] - verts[curr_v];
                let theta_out = out_vec.y.atan2(out_vec.x);
                let mut turn = (theta_rev - theta_out).rem_euclid(TAU);
                if turn <= 1e-14 {
                    turn = TAU;
                }
                if turn < best_turn {
                    best_turn = turn;
                    best_edge = Some(e_idx);
                }
            }

            let Some(chosen) = best_edge else {
                break;
            };
            used[chosen] = true;
            prev_u = curr_v;
            curr_v = edges[chosen].1;
        }

        if closed && ring_ids.len() >= 3 {
            let pts: Vec<Point> = ring_ids.into_iter().map(|id| verts[id]).collect();
            cycles.push(pts);
        }
    }

    cycles
}

fn simplify_collinear_ring(pts: &[Point], col_tol: f64, snap_eps: f64) -> Vec<Point> {
    let mut cur = pts.to_vec();
    loop {
        let n = cur.len();
        if n < 3 {
            return cur;
        }
        let mut next = Vec::with_capacity(n);
        let mut changed = false;

        for i in 0..n {
            let prev = cur[(i + n - 1) % n];
            let p = cur[i];
            let after = cur[(i + 1) % n];

            if p.dist(prev) <= snap_eps {
                changed = true;
                continue;
            }
            let seg = after - prev;
            let seg_len = seg.len();
            if seg_len <= snap_eps {
                // Zero-width spike
                changed = true;
                continue;
            }
            let perp_dist = (p - prev).cross(seg).abs() / seg_len;
            let between = (p - prev).dot(after - p) >= -snap_eps * seg_len;
            if perp_dist <= col_tol && between {
                changed = true;
                continue;
            }
            next.push(p);
        }

        cur = next;
        if !changed {
            break;
        }
    }
    cur
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{circle_path, polygon_path, rect_path, star_path};

    #[test]
    fn boolean_overlapping_rects() {
        let a = rect_path(0.0, 0.0, 10.0, 10.0, 0.0, 0.0);
        let b = rect_path(5.0, 0.0, 10.0, 10.0, 0.0, 0.0);

        let u = boolean_op(&a, &b, BoolOp::Union, 0.01);
        assert!((u.area() - 150.0).abs() < 1e-6);
        assert!(u.bbox().approx_eq(Rect::new(0.0, 0.0, 15.0, 10.0), 1e-6));
        assert_eq!(u.flatten(0.01)[0].points.len(), 4); // collinear vertices simplified!

        let inter = boolean_op(&a, &b, BoolOp::Intersection, 0.01);
        assert!((inter.area() - 50.0).abs() < 1e-6);
        assert!(inter
            .bbox()
            .approx_eq(Rect::new(5.0, 0.0, 10.0, 10.0), 1e-6));

        let diff = boolean_op(&a, &b, BoolOp::Difference, 0.01);
        assert!((diff.area() - 50.0).abs() < 1e-6);
        assert!(diff.bbox().approx_eq(Rect::new(0.0, 0.0, 5.0, 10.0), 1e-6));

        let xor = boolean_op(&a, &b, BoolOp::Exclusion, 0.01);
        assert!((xor.area() - 100.0).abs() < 1e-6);
        assert_eq!(xor.split_subpaths().len(), 2);
    }

    #[test]
    fn boolean_hole_creation_contained_shape() {
        let outer = rect_path(0.0, 0.0, 20.0, 20.0, 0.0, 0.0);
        let inner = rect_path(5.0, 5.0, 10.0, 10.0, 0.0, 0.0);

        let diff = boolean_op(&outer, &inner, BoolOp::Difference, 0.01);
        assert_eq!(diff.split_subpaths().len(), 2);
        assert!((diff.area() - 300.0).abs() < 1e-6);

        let xor = boolean_op(&outer, &inner, BoolOp::Exclusion, 0.01);
        assert_eq!(xor.split_subpaths().len(), 2);
        assert!((xor.area() - 300.0).abs() < 1e-6);

        let u = boolean_op(&outer, &inner, BoolOp::Union, 0.01);
        assert_eq!(u.split_subpaths().len(), 1);
        assert!((u.area() - 400.0).abs() < 1e-6);

        let inter = boolean_op(&outer, &inner, BoolOp::Intersection, 0.01);
        assert_eq!(inter.split_subpaths().len(), 1);
        assert!((inter.area() - 100.0).abs() < 1e-6);

        // Inner minus outer = empty
        let empty = boolean_op(&inner, &outer, BoolOp::Difference, 0.01);
        assert!(empty.is_empty());
    }

    #[test]
    fn boolean_disjoint_identical_and_touching() {
        let a = rect_path(0.0, 0.0, 10.0, 10.0, 0.0, 0.0);
        let disjoint = rect_path(20.0, 0.0, 10.0, 10.0, 0.0, 0.0);

        assert!((boolean_op(&a, &disjoint, BoolOp::Union, 0.01).area() - 200.0).abs() < 1e-6);
        assert!(boolean_op(&a, &disjoint, BoolOp::Intersection, 0.01).is_empty());
        assert!((boolean_op(&a, &disjoint, BoolOp::Difference, 0.01).area() - 100.0).abs() < 1e-6);
        assert!((boolean_op(&a, &disjoint, BoolOp::Exclusion, 0.01).area() - 200.0).abs() < 1e-6);

        // Identical shapes
        assert!((boolean_op(&a, &a, BoolOp::Union, 0.01).area() - 100.0).abs() < 1e-6);
        assert!((boolean_op(&a, &a, BoolOp::Intersection, 0.01).area() - 100.0).abs() < 1e-6);
        assert!(boolean_op(&a, &a, BoolOp::Difference, 0.01).is_empty());
        assert!(boolean_op(&a, &a, BoolOp::Exclusion, 0.01).is_empty());

        // Touching edge
        let touch = rect_path(10.0, 0.0, 10.0, 10.0, 0.0, 0.0);
        let u = boolean_op(&a, &touch, BoolOp::Union, 0.01);
        assert!((u.area() - 200.0).abs() < 1e-6);
        assert_eq!(u.split_subpaths().len(), 1);
        assert!(boolean_op(&a, &touch, BoolOp::Intersection, 0.01).is_empty());
    }

    #[test]
    fn boolean_non_convex_star_lshape_and_rings() {
        // L-shape minus smaller rect, plus star & circle intersection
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
        let notch = rect_path(5.0, 5.0, 10.0, 10.0, 0.0, 0.0);
        let diff = boolean_op(&l_shape, &notch, BoolOp::Difference, 0.01);
        // L-shape area = 300, overlap with notch is 75 (three 5x5 quadrants), remaining = 225
        assert!((diff.area() - 225.0).abs() < 1e-5);

        // Star XOR circle
        let star = star_path(0.0, 0.0, 20.0, 8.0, 5);
        let circ = circle_path(0.0, 0.0, 12.0);
        let u = boolean_op(&star, &circ, BoolOp::Union, 0.05);
        let inter = boolean_op(&star, &circ, BoolOp::Intersection, 0.05);
        let xor = boolean_op(&star, &circ, BoolOp::Exclusion, 0.05);
        // Inclusion-exclusion identities: Area(A ∪ B) + Area(A ∩ B) == Area(A) + Area(B)
        assert!(((u.area() + inter.area()) - (star.area() + circ.area())).abs() < 1.5);
        assert!((xor.area() - (u.area() - inter.area())).abs() < 1.0);

        // Boolean on a ring (shape that already has a hole)
        let ring = boolean_op(
            &rect_path(0.0, 0.0, 20.0, 20.0, 0.0, 0.0),
            &rect_path(5.0, 5.0, 10.0, 10.0, 0.0, 0.0),
            BoolOp::Difference,
            0.01,
        );
        let cut = rect_path(0.0, 0.0, 10.0, 20.0, 0.0, 0.0);
        let half_ring = boolean_op(&ring, &cut, BoolOp::Intersection, 0.01);
        assert!((half_ring.area() - 150.0).abs() < 1e-5);
    }

    #[test]
    fn boolean_diagonal_xor_pinch_vertex() {
        // Two overlapping squares creating a pinch-vertex XOR
        let a = rect_path(0.0, 0.0, 10.0, 10.0, 0.0, 0.0);
        let b = rect_path(5.0, 5.0, 10.0, 10.0, 0.0, 0.0);
        let xor = boolean_op(&a, &b, BoolOp::Exclusion, 0.01);
        // Each square is 100, overlap is 25, XOR area = 150 (two L-shapes touching at (5,10) and (10,5))
        assert!((xor.area() - 150.0).abs() < 1e-5);
        assert_eq!(xor.split_subpaths().len(), 2);
    }

    #[test]
    fn boolean_t_junction_nested_rings_rotated_and_deterministic() {
        // T-junction: smaller rect flush against bottom edge of larger rect
        let top = rect_path(0.0, 0.0, 10.0, 10.0, 0.0, 0.0);
        let stem = rect_path(2.0, 10.0, 6.0, 5.0, 0.0, 0.0);
        let u_t = boolean_op(&top, &stem, BoolOp::Union, 0.01);
        assert_eq!(u_t.split_subpaths().len(), 1);
        assert!((u_t.area() - 130.0).abs() < 1e-5);
        assert!(boolean_op(&top, &stem, BoolOp::Intersection, 0.01).is_empty());

        // Concentric nested rings: outer ring (1600 - 900 = 700) union inner ring (400 - 100 = 300)
        let outer_ring = boolean_op(
            &rect_path(0.0, 0.0, 40.0, 40.0, 0.0, 0.0),
            &rect_path(5.0, 5.0, 30.0, 30.0, 0.0, 0.0),
            BoolOp::Difference,
            0.01,
        );
        let inner_ring = boolean_op(
            &rect_path(10.0, 10.0, 20.0, 20.0, 0.0, 0.0),
            &rect_path(15.0, 15.0, 10.0, 10.0, 0.0, 0.0),
            BoolOp::Difference,
            0.01,
        );
        let bullseye = boolean_op(&outer_ring, &inner_ring, BoolOp::Union, 0.01);
        assert_eq!(bullseye.split_subpaths().len(), 4);
        assert!((bullseye.area() - 1000.0).abs() < 1e-4);

        // Rotated 45-degree overlapping squares + determinism check
        let sq = rect_path(-10.0, -10.0, 20.0, 20.0, 0.0, 0.0);
        let rot = sq.transform(crate::Transform::rotate_deg(45.0));
        let u1 = boolean_op(&sq, &rot, BoolOp::Union, 0.01);
        let u2 = boolean_op(&sq, &rot, BoolOp::Union, 0.01);
        assert_eq!(u1, u2);
        let inter = boolean_op(&sq, &rot, BoolOp::Intersection, 0.01);
        // Area of regular octagon intersection of two unit-20 squares at 45 deg: 800 * (sqrt(2) - 1) ≈ 331.37
        assert!((inter.area() - 800.0 * (2.0_f64.sqrt() - 1.0)).abs() < 1e-4);

        // Empty operand edge cases
        let empty = Path::new();
        assert!((boolean_op(&empty, &top, BoolOp::Union, 0.01).area() - 100.0).abs() < 1e-6);
        assert!(boolean_op(&empty, &top, BoolOp::Difference, 0.01).is_empty());
        assert!((boolean_op(&top, &empty, BoolOp::Difference, 0.01).area() - 100.0).abs() < 1e-6);
        assert!(boolean_op(&top, &empty, BoolOp::Intersection, 0.01).is_empty());
    }
}
