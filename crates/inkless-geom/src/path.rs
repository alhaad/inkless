//! SVG path representation, parser, serializer, exact Bezier bounding boxes, and adaptive flattening.

use std::f64::consts::PI;

use crate::transform::{fmt_num, parse_number};
use crate::{Point, Rect, Transform};

/// A single geometric path command (all coordinates absolute).
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum PathCmd {
    MoveTo(Point),
    LineTo(Point),
    QuadTo(Point, Point),
    CubicTo(Point, Point, Point),
    Close,
}

/// A flattened polyline subpath.
#[derive(Clone, Debug, PartialEq)]
pub struct Subpath {
    pub points: Vec<Point>,
    pub closed: bool,
}

impl Subpath {
    /// Creates a new flattened subpath.
    pub fn new(points: Vec<Point>, closed: bool) -> Self {
        Self { points, closed }
    }

    /// Signed area of this subpath via the shoelace formula.
    /// Positive for clockwise winding in Y-down (SVG) coordinates (or CCW in Y-up).
    pub fn signed_area(&self) -> f64 {
        let n = self.points.len();
        if n < 3 {
            return 0.0;
        }
        let mut sum = 0.0;
        for i in 0..n {
            let a = self.points[i];
            let b = self.points[(i + 1) % n];
            sum += a.cross(b);
        }
        0.5 * sum
    }

    /// Total polyline length (including closing edge if `closed`).
    pub fn length(&self) -> f64 {
        let n = self.points.len();
        if n < 2 {
            return 0.0;
        }
        let mut total = 0.0;
        for i in 0..(n - 1) {
            total += self.points[i].dist(self.points[i + 1]);
        }
        if self.closed {
            total += self.points[n - 1].dist(self.points[0]);
        }
        total
    }
}

/// A 2D vector path consisting of one or more subpaths made of lines and Bezier curves.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Path {
    pub cmds: Vec<PathCmd>,
}

impl Path {
    /// Creates an empty path.
    #[inline]
    pub fn new() -> Self {
        Self { cmds: Vec::new() }
    }

    /// Creates an empty path with preallocated command capacity.
    #[inline]
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            cmds: Vec::with_capacity(capacity),
        }
    }

    /// Returns `true` if the path contains no commands.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.cmds.is_empty()
    }

    /// Appends a `MoveTo` command.
    #[inline]
    pub fn move_to(&mut self, p: Point) {
        self.cmds.push(PathCmd::MoveTo(p));
    }

    /// Appends a `LineTo` command.
    #[inline]
    pub fn line_to(&mut self, p: Point) {
        self.cmds.push(PathCmd::LineTo(p));
    }

    /// Appends a `QuadTo` command.
    #[inline]
    pub fn quad_to(&mut self, c: Point, p: Point) {
        self.cmds.push(PathCmd::QuadTo(c, p));
    }

    /// Appends a `CubicTo` command.
    #[inline]
    pub fn cubic_to(&mut self, c1: Point, c2: Point, p: Point) {
        self.cmds.push(PathCmd::CubicTo(c1, c2, p));
    }

    /// Appends a `Close` command.
    #[inline]
    pub fn close(&mut self) {
        self.cmds.push(PathCmd::Close);
    }

    /// Parses an SVG path `d` attribute string supporting all SVG 1.1 / SVG 2 commands:
    /// `M/m`, `L/l`, `H/h`, `V/v`, `C/c`, `S/s`, `Q/q`, `T/t`, `A/a`, and `Z/z`.
    pub fn parse_svg(d: &str) -> Result<Path, String> {
        let bytes = d.as_bytes();
        let len = bytes.len();
        let mut pos = 0;

        let mut path = Path::new();
        let mut curr = Point::ZERO;
        let mut subpath_start = Point::ZERO;
        let mut last_cubic_ctrl: Option<Point> = None;
        let mut last_quad_ctrl: Option<Point> = None;
        let mut has_moveto = false;

        loop {
            skip_ws_and_commas(bytes, &mut pos);
            if pos >= len {
                break;
            }

            let cmd_byte = bytes[pos];
            if !cmd_byte.is_ascii_alphabetic() {
                return Err(format!(
                    "expected path command at byte offset {pos}, found '{}'",
                    cmd_byte as char
                ));
            }
            pos += 1;

            let mut cmd = cmd_byte as char;
            if !has_moveto && cmd != 'M' && cmd != 'm' {
                return Err(format!(
                    "SVG path must begin with 'M' or 'm', found '{cmd}'"
                ));
            }

            match cmd {
                'Z' | 'z' => {
                    path.close();
                    curr = subpath_start;
                    last_cubic_ctrl = None;
                    last_quad_ctrl = None;
                    continue;
                }
                _ => {}
            }

            let mut first_iter = true;
            loop {
                skip_ws_and_commas(bytes, &mut pos);
                if !first_iter && (pos >= len || !starts_number_or_flag(bytes[pos])) {
                    break;
                }
                if first_iter && pos >= len {
                    return Err(format!("missing arguments for command '{cmd}'"));
                }
                first_iter = false;

                match cmd {
                    'M' | 'm' => {
                        let x = parse_param_num(d, &mut pos)?;
                        let y = parse_param_num(d, &mut pos)?;
                        let target = if cmd == 'm' && has_moveto {
                            Point::new(curr.x + x, curr.y + y)
                        } else {
                            // First 'm' at start of path is absolute per SVG 1.1 §8.3.2
                            // (curr is (0,0) anyway, so this matches both).
                            Point::new(x, y)
                        };
                        path.move_to(target);
                        curr = target;
                        subpath_start = target;
                        has_moveto = true;
                        last_cubic_ctrl = None;
                        last_quad_ctrl = None;
                        // Subsequent implicit pairs become LineTo
                        cmd = if cmd == 'M' { 'L' } else { 'l' };
                    }
                    'L' | 'l' => {
                        let x = parse_param_num(d, &mut pos)?;
                        let y = parse_param_num(d, &mut pos)?;
                        let target = if cmd == 'l' {
                            Point::new(curr.x + x, curr.y + y)
                        } else {
                            Point::new(x, y)
                        };
                        path.line_to(target);
                        curr = target;
                        last_cubic_ctrl = None;
                        last_quad_ctrl = None;
                    }
                    'H' | 'h' => {
                        let x = parse_param_num(d, &mut pos)?;
                        let target = if cmd == 'h' {
                            Point::new(curr.x + x, curr.y)
                        } else {
                            Point::new(x, curr.y)
                        };
                        path.line_to(target);
                        curr = target;
                        last_cubic_ctrl = None;
                        last_quad_ctrl = None;
                    }
                    'V' | 'v' => {
                        let y = parse_param_num(d, &mut pos)?;
                        let target = if cmd == 'v' {
                            Point::new(curr.x, curr.y + y)
                        } else {
                            Point::new(curr.x, y)
                        };
                        path.line_to(target);
                        curr = target;
                        last_cubic_ctrl = None;
                        last_quad_ctrl = None;
                    }
                    'C' | 'c' => {
                        let x1 = parse_param_num(d, &mut pos)?;
                        let y1 = parse_param_num(d, &mut pos)?;
                        let x2 = parse_param_num(d, &mut pos)?;
                        let y2 = parse_param_num(d, &mut pos)?;
                        let x = parse_param_num(d, &mut pos)?;
                        let y = parse_param_num(d, &mut pos)?;
                        let (c1, c2, target) = if cmd == 'c' {
                            (
                                Point::new(curr.x + x1, curr.y + y1),
                                Point::new(curr.x + x2, curr.y + y2),
                                Point::new(curr.x + x, curr.y + y),
                            )
                        } else {
                            (Point::new(x1, y1), Point::new(x2, y2), Point::new(x, y))
                        };
                        path.cubic_to(c1, c2, target);
                        last_cubic_ctrl = Some(c2);
                        last_quad_ctrl = None;
                        curr = target;
                    }
                    'S' | 's' => {
                        let x2 = parse_param_num(d, &mut pos)?;
                        let y2 = parse_param_num(d, &mut pos)?;
                        let x = parse_param_num(d, &mut pos)?;
                        let y = parse_param_num(d, &mut pos)?;
                        let c1 = match last_cubic_ctrl {
                            Some(prev) => Point::new(2.0 * curr.x - prev.x, 2.0 * curr.y - prev.y),
                            None => curr,
                        };
                        let (c2, target) = if cmd == 's' {
                            (
                                Point::new(curr.x + x2, curr.y + y2),
                                Point::new(curr.x + x, curr.y + y),
                            )
                        } else {
                            (Point::new(x2, y2), Point::new(x, y))
                        };
                        path.cubic_to(c1, c2, target);
                        last_cubic_ctrl = Some(c2);
                        last_quad_ctrl = None;
                        curr = target;
                    }
                    'Q' | 'q' => {
                        let x1 = parse_param_num(d, &mut pos)?;
                        let y1 = parse_param_num(d, &mut pos)?;
                        let x = parse_param_num(d, &mut pos)?;
                        let y = parse_param_num(d, &mut pos)?;
                        let (c, target) = if cmd == 'q' {
                            (
                                Point::new(curr.x + x1, curr.y + y1),
                                Point::new(curr.x + x, curr.y + y),
                            )
                        } else {
                            (Point::new(x1, y1), Point::new(x, y))
                        };
                        path.quad_to(c, target);
                        last_quad_ctrl = Some(c);
                        last_cubic_ctrl = None;
                        curr = target;
                    }
                    'T' | 't' => {
                        let x = parse_param_num(d, &mut pos)?;
                        let y = parse_param_num(d, &mut pos)?;
                        let c = match last_quad_ctrl {
                            Some(prev) => Point::new(2.0 * curr.x - prev.x, 2.0 * curr.y - prev.y),
                            None => curr,
                        };
                        let target = if cmd == 't' {
                            Point::new(curr.x + x, curr.y + y)
                        } else {
                            Point::new(x, y)
                        };
                        path.quad_to(c, target);
                        last_quad_ctrl = Some(c);
                        last_cubic_ctrl = None;
                        curr = target;
                    }
                    'A' | 'a' => {
                        let rx = parse_param_num(d, &mut pos)?;
                        let ry = parse_param_num(d, &mut pos)?;
                        let x_rot = parse_param_num(d, &mut pos)?;
                        let large_arc = parse_arc_flag(bytes, &mut pos)?;
                        let sweep = parse_arc_flag(bytes, &mut pos)?;
                        let x = parse_param_num(d, &mut pos)?;
                        let y = parse_param_num(d, &mut pos)?;
                        let target = if cmd == 'a' {
                            Point::new(curr.x + x, curr.y + y)
                        } else {
                            Point::new(x, y)
                        };
                        arc_to_cubics(&mut path, curr, rx, ry, x_rot, large_arc, sweep, target);
                        curr = target;
                        last_cubic_ctrl = None;
                        last_quad_ctrl = None;
                    }
                    other => {
                        return Err(format!("unknown SVG path command '{other}'"));
                    }
                }
            }
        }

        Ok(path)
    }

    /// Serializes the path to a compact SVG `d` attribute string, rounding coordinates to
    /// `precision` decimal places and trimming trailing zeros.
    pub fn to_svg_d(&self, precision: usize) -> String {
        let mut out = String::new();
        for (i, cmd) in self.cmds.iter().enumerate() {
            if i > 0 {
                out.push(' ');
            }
            match *cmd {
                PathCmd::MoveTo(p) => {
                    out.push('M');
                    out.push_str(&fmt_num(p.x, precision));
                    out.push(' ');
                    out.push_str(&fmt_num(p.y, precision));
                }
                PathCmd::LineTo(p) => {
                    out.push('L');
                    out.push_str(&fmt_num(p.x, precision));
                    out.push(' ');
                    out.push_str(&fmt_num(p.y, precision));
                }
                PathCmd::QuadTo(c, p) => {
                    out.push('Q');
                    out.push_str(&fmt_num(c.x, precision));
                    out.push(' ');
                    out.push_str(&fmt_num(c.y, precision));
                    out.push(' ');
                    out.push_str(&fmt_num(p.x, precision));
                    out.push(' ');
                    out.push_str(&fmt_num(p.y, precision));
                }
                PathCmd::CubicTo(c1, c2, p) => {
                    out.push('C');
                    out.push_str(&fmt_num(c1.x, precision));
                    out.push(' ');
                    out.push_str(&fmt_num(c1.y, precision));
                    out.push(' ');
                    out.push_str(&fmt_num(c2.x, precision));
                    out.push(' ');
                    out.push_str(&fmt_num(c2.y, precision));
                    out.push(' ');
                    out.push_str(&fmt_num(p.x, precision));
                    out.push(' ');
                    out.push_str(&fmt_num(p.y, precision));
                }
                PathCmd::Close => {
                    out.push('Z');
                }
            }
        }
        out
    }

    /// Applies an affine transform to every control point and endpoint in the path.
    pub fn transform(&self, t: Transform) -> Path {
        let cmds = self
            .cmds
            .iter()
            .map(|&cmd| match cmd {
                PathCmd::MoveTo(p) => PathCmd::MoveTo(t.apply(p)),
                PathCmd::LineTo(p) => PathCmd::LineTo(t.apply(p)),
                PathCmd::QuadTo(c, p) => PathCmd::QuadTo(t.apply(c), t.apply(p)),
                PathCmd::CubicTo(c1, c2, p) => {
                    PathCmd::CubicTo(t.apply(c1), t.apply(c2), t.apply(p))
                }
                PathCmd::Close => PathCmd::Close,
            })
            .collect();
        Path { cmds }
    }

    /// Computes the **exact** geometric bounding box of the path by analytically solving
    /// quadratic and cubic Bezier derivatives (`B'(t) = 0`) for tight extrema.
    pub fn bbox(&self) -> Rect {
        let mut rect = Rect::empty();
        let mut curr = Point::ZERO;
        let mut start = Point::ZERO;

        for &cmd in &self.cmds {
            match cmd {
                PathCmd::MoveTo(p) => {
                    rect.include_point(p);
                    curr = p;
                    start = p;
                }
                PathCmd::LineTo(p) => {
                    rect.include_point(curr);
                    rect.include_point(p);
                    curr = p;
                }
                PathCmd::QuadTo(c, p) => {
                    let (min_x, max_x) = quad_extrema_1d(curr.x, c.x, p.x);
                    let (min_y, max_y) = quad_extrema_1d(curr.y, c.y, p.y);
                    rect.include_point(Point::new(min_x, min_y));
                    rect.include_point(Point::new(max_x, max_y));
                    curr = p;
                }
                PathCmd::CubicTo(c1, c2, p) => {
                    let (min_x, max_x) = cubic_extrema_1d(curr.x, c1.x, c2.x, p.x);
                    let (min_y, max_y) = cubic_extrema_1d(curr.y, c1.y, c2.y, p.y);
                    rect.include_point(Point::new(min_x, min_y));
                    rect.include_point(Point::new(max_x, max_y));
                    curr = p;
                }
                PathCmd::Close => {
                    curr = start;
                }
            }
        }
        rect
    }

    /// Computes the visual bounding box expanded by half of `stroke_width`.
    pub fn visual_bbox(&self, stroke_width: f64) -> Rect {
        let b = self.bbox();
        if b.is_empty() {
            b
        } else {
            b.expand(stroke_width.max(0.0) * 0.5)
        }
    }

    /// Adaptively flattens all curves using de Casteljau subdivision within `tolerance`.
    pub fn flatten(&self, tolerance: f64) -> Vec<Subpath> {
        let tol = tolerance.max(1e-6);
        let mut subpaths = Vec::new();
        let mut curr_pts: Vec<Point> = Vec::new();
        let mut curr = Point::ZERO;
        let mut start = Point::ZERO;

        let flush = |pts: &mut Vec<Point>, closed: bool, out: &mut Vec<Subpath>| {
            if pts.is_empty() {
                return;
            }
            if closed && pts.len() > 1 && pts[0].dist(*pts.last().unwrap()) <= 1e-12 {
                pts.pop();
            }
            if !pts.is_empty() {
                out.push(Subpath {
                    points: std::mem::take(pts),
                    closed,
                });
            }
        };

        for &cmd in &self.cmds {
            match cmd {
                PathCmd::MoveTo(p) => {
                    flush(&mut curr_pts, false, &mut subpaths);
                    curr_pts.push(p);
                    curr = p;
                    start = p;
                }
                PathCmd::LineTo(p) => {
                    if curr_pts.is_empty() {
                        curr_pts.push(curr);
                        start = curr;
                    }
                    push_dedup(&mut curr_pts, p);
                    curr = p;
                }
                PathCmd::QuadTo(c, p) => {
                    if curr_pts.is_empty() {
                        curr_pts.push(curr);
                        start = curr;
                    }
                    flatten_quad(curr, c, p, tol, 0, &mut curr_pts);
                    curr = p;
                }
                PathCmd::CubicTo(c1, c2, p) => {
                    if curr_pts.is_empty() {
                        curr_pts.push(curr);
                        start = curr;
                    }
                    flatten_cubic(curr, c1, c2, p, tol, 0, &mut curr_pts);
                    curr = p;
                }
                PathCmd::Close => {
                    flush(&mut curr_pts, true, &mut subpaths);
                    curr = start;
                }
            }
        }
        flush(&mut curr_pts, false, &mut subpaths);
        subpaths
    }

    /// Reconstructs a polyline `Path` from flattened `Subpath`s.
    pub fn from_subpaths(subpaths: &[Subpath]) -> Path {
        let mut path = Path::new();
        for sp in subpaths {
            if sp.points.is_empty() {
                continue;
            }
            path.move_to(sp.points[0]);
            for &p in &sp.points[1..] {
                path.line_to(p);
            }
            if sp.closed {
                path.close();
            }
        }
        path
    }

    /// Reverses the direction of every subpath while preserving exact Bezier curves.
    pub fn reverse(&self) -> Path {
        let mut out = Path::with_capacity(self.cmds.len());
        for sub in self.split_subpaths() {
            reverse_single_subpath(&sub, &mut out);
        }
        out
    }

    /// Appends all commands of `other` onto `self`.
    pub fn append(&mut self, other: &Path) {
        self.cmds.extend_from_slice(&other.cmds);
    }

    /// Splits a compound path into individual single-subpath `Path`s (Inkscape `path-break-apart`).
    pub fn split_subpaths(&self) -> Vec<Path> {
        let mut result = Vec::new();
        let mut current = Path::new();

        for &cmd in &self.cmds {
            if matches!(cmd, PathCmd::MoveTo(_)) && !current.is_empty() {
                result.push(std::mem::take(&mut current));
            }
            current.cmds.push(cmd);
        }
        if !current.is_empty() {
            result.push(current);
        }
        result
    }

    /// Exact signed enclosed area via Green's theorem (supports lines, quadratic, and cubic Beziers).
    pub fn signed_area(&self) -> f64 {
        let mut total = 0.0;
        let mut curr = Point::ZERO;
        let mut start = Point::ZERO;
        let mut in_subpath = false;

        for &cmd in &self.cmds {
            match cmd {
                PathCmd::MoveTo(p) => {
                    if in_subpath {
                        total += 0.5 * curr.cross(start);
                    }
                    curr = p;
                    start = p;
                    in_subpath = true;
                }
                PathCmd::LineTo(p) => {
                    total += 0.5 * curr.cross(p);
                    curr = p;
                }
                PathCmd::QuadTo(c, p) => {
                    let c1 = curr + (c - curr) * (2.0 / 3.0);
                    let c2 = p + (c - p) * (2.0 / 3.0);
                    total += cubic_green_area(curr, c1, c2, p);
                    curr = p;
                }
                PathCmd::CubicTo(c1, c2, p) => {
                    total += cubic_green_area(curr, c1, c2, p);
                    curr = p;
                }
                PathCmd::Close => {
                    total += 0.5 * curr.cross(start);
                    curr = start;
                    in_subpath = false;
                }
            }
        }
        if in_subpath {
            total += 0.5 * curr.cross(start);
        }
        total
    }

    /// Unsigned enclosed area (`signed_area().abs()`).
    pub fn area(&self) -> f64 {
        self.signed_area().abs()
    }

    /// Total arc length of all subpaths (computed via fine adaptive flattening).
    pub fn length(&self) -> f64 {
        let b = self.bbox();
        if b.is_empty() {
            return 0.0;
        }
        let diag = b.width().hypot(b.height());
        let tol = (diag * 1e-5).clamp(1e-6, 1e-2);
        self.flatten(tol).iter().map(Subpath::length).sum()
    }
}

/// Exact Green's theorem integral `0.5 * ∫(x dy - y dx)` along a cubic Bezier segment.
#[inline]
fn cubic_green_area(p0: Point, p1: Point, p2: Point, p3: Point) -> f64 {
    (6.0 * p0.cross(p1)
        + 3.0 * p0.cross(p2)
        + p0.cross(p3)
        + 3.0 * p1.cross(p2)
        + 3.0 * p1.cross(p3)
        + 6.0 * p2.cross(p3))
        / 20.0
}

#[inline]
fn eval_quad_1d(p0: f64, p1: f64, p2: f64, t: f64) -> f64 {
    let mt = 1.0 - t;
    mt * mt * p0 + 2.0 * mt * t * p1 + t * t * p2
}

#[inline]
fn eval_cubic_1d(p0: f64, p1: f64, p2: f64, p3: f64, t: f64) -> f64 {
    let mt = 1.0 - t;
    let mt2 = mt * mt;
    let t2 = t * t;
    mt2 * mt * p0 + 3.0 * mt2 * t * p1 + 3.0 * mt * t2 * p2 + t2 * t * p3
}

fn quad_extrema_1d(p0: f64, p1: f64, p2: f64) -> (f64, f64) {
    let mut min_v = p0.min(p2);
    let mut max_v = p0.max(p2);
    let denom = p0 - 2.0 * p1 + p2;
    if denom.abs() > 1e-12 {
        let t = (p0 - p1) / denom;
        if t > 0.0 && t < 1.0 {
            let v = eval_quad_1d(p0, p1, p2, t);
            min_v = min_v.min(v);
            max_v = max_v.max(v);
        }
    }
    (min_v, max_v)
}

fn cubic_extrema_1d(p0: f64, p1: f64, p2: f64, p3: f64) -> (f64, f64) {
    let mut min_v = p0.min(p3);
    let mut max_v = p0.max(p3);

    // Derivative B'(t) = 3 * (a * t^2 + 2 * b * t + c) = 0
    let a = -p0 + 3.0 * p1 - 3.0 * p2 + p3;
    let b = p0 - 2.0 * p1 + p2;
    let c = p1 - p0;

    if a.abs() < 1e-12 {
        if b.abs() > 1e-12 {
            let t = -c / (2.0 * b);
            if t > 0.0 && t < 1.0 {
                let v = eval_cubic_1d(p0, p1, p2, p3, t);
                min_v = min_v.min(v);
                max_v = max_v.max(v);
            }
        }
    } else {
        let disc = b * b - a * c;
        if disc >= 0.0 {
            let sd = disc.sqrt();
            for t in [(-b - sd) / a, (-b + sd) / a] {
                if t > 0.0 && t < 1.0 {
                    let v = eval_cubic_1d(p0, p1, p2, p3, t);
                    min_v = min_v.min(v);
                    max_v = max_v.max(v);
                }
            }
        }
    }

    (min_v, max_v)
}

fn push_dedup(pts: &mut Vec<Point>, p: Point) {
    if pts.last().is_none_or(|&last| last.dist(p) > 1e-12) {
        pts.push(p);
    }
}

fn flatten_quad(p0: Point, p1: Point, p2: Point, tol: f64, depth: u32, out: &mut Vec<Point>) {
    // Exact max deviation of quadratic Bezier from chord occurs at t = 0.5: |(p0 - 2*p1 + p2) / 4|
    let dev = p0 - p1 * 2.0 + p2;
    if depth >= 16 || dev.len_sq() <= 16.0 * tol * tol {
        push_dedup(out, p2);
        return;
    }
    let q0 = p0.lerp(p1, 0.5);
    let q1 = p1.lerp(p2, 0.5);
    let m = q0.lerp(q1, 0.5);
    flatten_quad(p0, q0, m, tol, depth + 1, out);
    flatten_quad(m, q1, p2, tol, depth + 1, out);
}

fn flatten_cubic(
    p0: Point,
    p1: Point,
    p2: Point,
    p3: Point,
    tol: f64,
    depth: u32,
    out: &mut Vec<Point>,
) {
    // Exact upper bound on |B(t) - L(t)| <= 0.25 * max(|3*p1 - 2*p0 - p3|, |3*p2 - p0 - 2*p3|)
    let u = p1 * 3.0 - p0 * 2.0 - p3;
    let v = p2 * 3.0 - p0 - p3 * 2.0;
    let max_sq = u.len_sq().max(v.len_sq());
    if depth >= 16 || max_sq <= 16.0 * tol * tol {
        push_dedup(out, p3);
        return;
    }
    let p01 = p0.lerp(p1, 0.5);
    let p12 = p1.lerp(p2, 0.5);
    let p23 = p2.lerp(p3, 0.5);
    let p012 = p01.lerp(p12, 0.5);
    let p123 = p12.lerp(p23, 0.5);
    let m = p012.lerp(p123, 0.5);
    flatten_cubic(p0, p01, p012, m, tol, depth + 1, out);
    flatten_cubic(m, p123, p23, p3, tol, depth + 1, out);
}

#[derive(Copy, Clone)]
enum Seg {
    Line(Point, Point),
    Quad(Point, Point, Point),
    Cubic(Point, Point, Point, Point),
}

fn reverse_single_subpath(sub: &Path, out: &mut Path) {
    let mut start = Point::ZERO;
    let mut curr = Point::ZERO;
    let mut has_start = false;
    let mut closed = false;
    let mut segs: Vec<Seg> = Vec::new();

    for &cmd in &sub.cmds {
        match cmd {
            PathCmd::MoveTo(p) => {
                start = p;
                curr = p;
                has_start = true;
            }
            PathCmd::LineTo(p) => {
                segs.push(Seg::Line(curr, p));
                curr = p;
            }
            PathCmd::QuadTo(c, p) => {
                segs.push(Seg::Quad(curr, c, p));
                curr = p;
            }
            PathCmd::CubicTo(c1, c2, p) => {
                segs.push(Seg::Cubic(curr, c1, c2, p));
                curr = p;
            }
            PathCmd::Close => {
                if has_start && curr.dist(start) > 1e-12 {
                    segs.push(Seg::Line(curr, start));
                    curr = start;
                }
                closed = true;
            }
        }
    }

    if !has_start {
        return;
    }
    if segs.is_empty() {
        out.move_to(start);
        if closed {
            out.close();
        }
        return;
    }

    out.move_to(curr);
    let total = segs.len();
    for (idx, seg) in segs.into_iter().rev().enumerate() {
        let is_last = idx + 1 == total;
        match seg {
            Seg::Line(a, _b) => {
                // If closed and this final line just returns to start, Close covers it cleanly.
                if !(closed && is_last && a.dist(curr) <= 1e-12) {
                    out.line_to(a);
                }
            }
            Seg::Quad(a, c, _b) => out.quad_to(c, a),
            Seg::Cubic(a, c1, c2, _b) => out.cubic_to(c2, c1, a),
        }
    }
    if closed {
        out.close();
    }
}

/// Converts an SVG elliptical arc to 1..=4 exact cubic Bezier segments per W3C SVG 1.1 F.6.5/F.6.6.
#[allow(clippy::too_many_arguments)]
fn arc_to_cubics(
    path: &mut Path,
    p1: Point,
    rx_in: f64,
    ry_in: f64,
    x_axis_rotation_deg: f64,
    large_arc: bool,
    sweep: bool,
    p2: Point,
) {
    if p1.dist(p2) <= 1e-12 {
        return;
    }
    let mut rx = rx_in.abs();
    let mut ry = ry_in.abs();
    if rx <= 1e-12 || ry <= 1e-12 {
        path.line_to(p2);
        return;
    }

    let phi = x_axis_rotation_deg.to_radians();
    let (sin_phi, cos_phi) = phi.sin_cos();

    // Step 1 (F.6.5.1): Compute (x1', y1')
    let dx2 = 0.5 * (p1.x - p2.x);
    let dy2 = 0.5 * (p1.y - p2.y);
    let x1p = cos_phi * dx2 + sin_phi * dy2;
    let y1p = -sin_phi * dx2 + cos_phi * dy2;

    // Step 2 (F.6.6.2 - F.6.6.3): Scale radii up if needed
    let x1p2 = x1p * x1p;
    let y1p2 = y1p * y1p;
    let mut rx2 = rx * rx;
    let mut ry2 = ry * ry;
    let lambda = x1p2 / rx2 + y1p2 / ry2;
    if lambda > 1.0 {
        let s = lambda.sqrt();
        rx *= s;
        ry *= s;
        rx2 = rx * rx;
        ry2 = ry * ry;
    }

    // Step 3 (F.6.5.2): Compute center (cx', cy')
    let denom = rx2 * y1p2 + ry2 * x1p2;
    if denom <= 1e-24 {
        path.line_to(p2);
        return;
    }
    let num = (rx2 * ry2 - rx2 * y1p2 - ry2 * x1p2).max(0.0);
    let sign = if large_arc == sweep { -1.0 } else { 1.0 };
    let coef = sign * (num / denom).sqrt();
    let cxp = coef * (rx * y1p / ry);
    let cyp = coef * -(ry * x1p / rx);

    // Step 4 (F.6.5.3): Compute center (cx, cy)
    let cx = cos_phi * cxp - sin_phi * cyp + 0.5 * (p1.x + p2.x);
    let cy = sin_phi * cxp + cos_phi * cyp + 0.5 * (p1.y + p2.y);

    // Step 5 (F.6.5.5 - F.6.5.6): Compute theta1 and dtheta
    let ux = (x1p - cxp) / rx;
    let uy = (y1p - cyp) / ry;
    let vx = (-x1p - cxp) / rx;
    let vy = (-y1p - cyp) / ry;

    let theta1 = vec_angle(1.0, 0.0, ux, uy);
    let mut dtheta = vec_angle(ux, uy, vx, vy);
    if !sweep && dtheta > 0.0 {
        dtheta -= 2.0 * PI;
    } else if sweep && dtheta < 0.0 {
        dtheta += 2.0 * PI;
    }

    // Split into segments of at most 90 degrees each
    let n_segs = (dtheta.abs() / (PI * 0.5)).ceil().max(1.0) as usize;
    let delta = dtheta / (n_segs as f64);
    let alpha = (4.0 / 3.0) * (delta * 0.25).tan();

    let map_unit = |px: f64, py: f64| -> Point {
        Point::new(
            cx + cos_phi * rx * px - sin_phi * ry * py,
            cy + sin_phi * rx * px + cos_phi * ry * py,
        )
    };

    for i in 0..n_segs {
        let t1 = theta1 + delta * (i as f64);
        let t2 = theta1 + delta * ((i + 1) as f64);
        let (s1, c1) = t1.sin_cos();
        let (s2, c2) = t2.sin_cos();

        let ctrl1 = map_unit(c1 - alpha * s1, s1 + alpha * c1);
        let ctrl2 = map_unit(c2 + alpha * s2, s2 - alpha * c2);
        let end = if i + 1 == n_segs {
            p2
        } else {
            map_unit(c2, s2)
        };
        path.cubic_to(ctrl1, ctrl2, end);
    }
}

#[inline]
fn vec_angle(ux: f64, uy: f64, vx: f64, vy: f64) -> f64 {
    let cross = ux * vy - uy * vx;
    let dot = ux * vx + uy * vy;
    cross.atan2(dot)
}

fn skip_ws_and_commas(bytes: &[u8], pos: &mut usize) {
    while *pos < bytes.len() && (bytes[*pos].is_ascii_whitespace() || bytes[*pos] == b',') {
        *pos += 1;
    }
}

fn starts_number_or_flag(b: u8) -> bool {
    b.is_ascii_digit() || b == b'+' || b == b'-' || b == b'.'
}

fn parse_param_num(s: &str, pos: &mut usize) -> Result<f64, String> {
    skip_ws_and_commas(s.as_bytes(), pos);
    parse_number(s, pos)
}

fn parse_arc_flag(bytes: &[u8], pos: &mut usize) -> Result<bool, String> {
    skip_ws_and_commas(bytes, pos);
    if *pos >= bytes.len() {
        return Err("unexpected end of path while parsing arc flag".to_string());
    }
    match bytes[*pos] {
        b'0' => {
            *pos += 1;
            Ok(false)
        }
        b'1' => {
            *pos += 1;
            Ok(true)
        }
        other => Err(format!(
            "expected arc flag '0' or '1' at byte offset {}, found '{}'",
            *pos, other as char
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_compressed_tokens_and_scientific_notation() {
        let p = Path::parse_svg("M10-5L.5.5 1e2-2.5e1h5v-3z").unwrap();
        assert_eq!(
            p.cmds,
            vec![
                PathCmd::MoveTo(Point::new(10.0, -5.0)),
                PathCmd::LineTo(Point::new(0.5, 0.5)),
                PathCmd::LineTo(Point::new(100.0, -25.0)),
                PathCmd::LineTo(Point::new(105.0, -25.0)),
                PathCmd::LineTo(Point::new(105.0, -28.0)),
                PathCmd::Close,
            ]
        );
    }

    #[test]
    fn parse_compressed_arc_flags() {
        // Semicircle from (0, 0) to (10, 0) with radius 5: a5 5 0 0110 0
        let p = Path::parse_svg("M0 0a5 5 0 0110 0").unwrap();
        assert!(p.cmds.len() >= 3); // MoveTo + 2 cubics
        let b = p.bbox();
        // Sweep=1 in Y-down curves through (5, -5)
        assert!(b.approx_eq(Rect::new(0.0, -5.0, 10.0, 0.0), 1e-3));

        // Full circle via two arcs with compressed flags
        let circle = Path::parse_svg("M10 0A10 10 0 10-10 0a10 10 0 1020 0Z").unwrap();
        assert!(circle
            .bbox()
            .approx_eq(Rect::new(-10.0, -10.0, 10.0, 10.0), 1e-3));
        assert!((circle.area() - PI * 100.0).abs() < 0.2);
    }

    #[test]
    fn parse_smooth_cubic_and_quad() {
        let p = Path::parse_svg("M0 0 C0 10 10 10 10 0 S20 -10 20 0").unwrap();
        // Reflected c1 for S should be (10, -10)
        assert_eq!(
            p.cmds[2],
            PathCmd::CubicTo(
                Point::new(10.0, -10.0),
                Point::new(20.0, -10.0),
                Point::new(20.0, 0.0)
            )
        );

        let q = Path::parse_svg("M0 0 Q5 10 10 0 T20 0").unwrap();
        assert_eq!(
            q.cmds[2],
            PathCmd::QuadTo(Point::new(15.0, -10.0), Point::new(20.0, 0.0))
        );
    }

    #[test]
    fn exact_bezier_extrema_bbox() {
        // Cubic arch: P0=(0,0), P1=(0,100), P2=(100,100), P3=(100,0)
        // Control hull max_y is 100, but true curve max_y at t=0.5 is 75!
        let p = Path::parse_svg("M0 0 C0 100 100 100 100 0").unwrap();
        let b = p.bbox();
        assert!(b.approx_eq(Rect::new(0.0, 0.0, 100.0, 75.0), 1e-12));

        // Visual bbox adds half stroke width
        let vb = p.visual_bbox(10.0);
        assert!(vb.approx_eq(Rect::new(-5.0, -5.0, 105.0, 80.0), 1e-12));

        // Quadratic arch: P0=(0,0), P1=(50,100), P2=(100,0) -> true max_y at t=0.5 is 50!
        let q = Path::parse_svg("M0 0 Q50 100 100 0").unwrap();
        assert!(q.bbox().approx_eq(Rect::new(0.0, 0.0, 100.0, 50.0), 1e-12));

        // S-curve cubic with horizontal overshoot beyond endpoints
        // x(t): p0=0, p1=-50, p2=150, p3=100
        let s = Path::parse_svg("M0 0 C-50 30 150 70 100 100").unwrap();
        let sb = s.bbox();
        assert!(sb.min_x < 0.0 && sb.min_x > -50.0);
        assert!(sb.max_x > 100.0 && sb.max_x < 150.0);
    }

    #[test]
    fn to_svg_d_roundtrip_and_reverse_and_split() {
        let p = Path::parse_svg("M0 0 L10.5 0 L10.5 20 Z M30 30 L40 30 L40 40 Z").unwrap();
        let d = p.to_svg_d(4);
        assert_eq!(d, "M0 0 L10.5 0 L10.5 20 Z M30 30 L40 30 L40 40 Z");

        let parts = p.split_subpaths();
        assert_eq!(parts.len(), 2);
        assert!((parts[0].area() - 105.0).abs() < 1e-9);
        assert!((parts[1].area() - 50.0).abs() < 1e-9);

        let rev = parts[0].reverse();
        assert!((rev.signed_area() + parts[0].signed_area()).abs() < 1e-9);
        assert!((rev.length() - parts[0].length()).abs() < 1e-6);
    }

    #[test]
    fn flatten_and_from_subpaths() {
        let p = Path::parse_svg("M0 0 C0 100 100 100 100 0").unwrap();
        let sps = p.flatten(0.1);
        assert_eq!(sps.len(), 1);
        assert!(!sps[0].closed);
        assert!(sps[0].points.len() > 8);
        assert!(sps[0]
            .points
            .first()
            .unwrap()
            .approx_eq(Point::new(0.0, 0.0), 1e-12));
        assert!(sps[0]
            .points
            .last()
            .unwrap()
            .approx_eq(Point::new(100.0, 0.0), 1e-12));

        let rebuilt = Path::from_subpaths(&sps);
        assert!(rebuilt.bbox().approx_eq(p.bbox(), 0.1));
    }

    #[test]
    fn parse_relative_moveto_after_close_and_implicit_lines() {
        // After Z, curr resets to subpath_start (10, 10), so m5 5 moves to (15, 15).
        let p = Path::parse_svg("M10 10 20 10 20 20 Z m5 5 10 0 0 10 z").unwrap();
        let parts = p.split_subpaths();
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[1].cmds[0], PathCmd::MoveTo(Point::new(15.0, 15.0)));
        assert_eq!(parts[1].cmds[1], PathCmd::LineTo(Point::new(25.0, 15.0)));
        assert_eq!(parts[1].cmds[2], PathCmd::LineTo(Point::new(25.0, 25.0)));
    }

    #[test]
    fn parse_arc_scale_up_zero_radius_rotation_and_all_flags() {
        // Radii too small (F.6.6 scale-up): rx=1, ry=1 from (0,0) to (10,0) -> scaled to r=5
        let scaled = Path::parse_svg("M0 0 A1 1 0 0 1 10 0").unwrap();
        assert!(scaled
            .bbox()
            .approx_eq(Rect::new(0.0, -5.0, 10.0, 0.0), 1e-3));

        // Zero radius -> straight line
        let straight = Path::parse_svg("M0 0 A0 5 0 0 1 10 0").unwrap();
        assert_eq!(
            straight.cmds,
            vec![
                PathCmd::MoveTo(Point::new(0.0, 0.0)),
                PathCmd::LineTo(Point::new(10.0, 0.0)),
            ]
        );

        // Rotated elliptical arc: 45-degree rotated ellipse endpoints match exactly
        let rot = Path::parse_svg("M0 0 A20 10 45 1 0 15 15").unwrap();
        if let PathCmd::CubicTo(_, _, end) = *rot.cmds.last().unwrap() {
            assert!(end.approx_eq(Point::new(15.0, 15.0), 1e-12));
        } else {
            panic!("expected cubic arc");
        }

        // Large-arc flag produces strictly longer path than small-arc flag
        let small = Path::parse_svg("M0 0 A10 10 0 0 1 10 10").unwrap();
        let large = Path::parse_svg("M0 0 A10 10 0 1 1 10 10").unwrap();
        assert!(large.length() > 2.5 * small.length());
    }

    #[test]
    fn smooth_curves_after_non_curve_and_cubic_reverse_and_transform() {
        // S after L uses current point as c1; T after L uses current point as c
        let p = Path::parse_svg("M0 0 L10 0 S20 10 30 0 L40 0 T50 0").unwrap();
        assert_eq!(
            p.cmds[2],
            PathCmd::CubicTo(
                Point::new(10.0, 0.0),
                Point::new(20.0, 10.0),
                Point::new(30.0, 0.0),
            )
        );
        assert_eq!(
            p.cmds[4],
            PathCmd::QuadTo(Point::new(40.0, 0.0), Point::new(50.0, 0.0))
        );

        // Reversing a cubic path preserves bbox and length, and double-reverse restores endpoints
        let rev = p.reverse();
        assert!(rev.bbox().approx_eq(p.bbox(), 1e-9));
        assert!((rev.length() - p.length()).abs() < 1e-4);

        // Transforming a curve transforms its exact bbox accurately
        let arch = Path::parse_svg("M0 0 C0 100 100 100 100 0").unwrap();
        let moved =
            arch.transform(Transform::translate(10.0, -20.0).then(Transform::scale(2.0, 2.0)));
        assert!(moved
            .bbox()
            .approx_eq(Rect::new(10.0, -20.0, 210.0, 130.0), 1e-9));

        // Negative zero does not serialize as "-0"
        let tiny_neg = Path::from_subpaths(&[Subpath::new(vec![Point::new(-1e-9, 0.0)], false)]);
        assert_eq!(tiny_neg.to_svg_d(2), "M0 0");
    }
}
