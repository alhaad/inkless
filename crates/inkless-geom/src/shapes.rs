//! Conversion of SVG geometric primitives (rect, circle, ellipse, line, polygon, star) to `Path`.

use std::f64::consts::PI;

use crate::{Path, Point};

/// Cubic Bezier handle ratio for approximating a quarter circle: `4/3 * (sqrt(2) - 1)`.
pub const KAPPA: f64 = 0.5522847498307936;

/// Converts a rectangle (optionally with rounded corners `rx`, `ry`) into a closed `Path`.
pub fn rect_path(x: f64, y: f64, w: f64, h: f64, rx: f64, ry: f64) -> Path {
    let mut path = Path::new();
    if w <= 0.0 || h <= 0.0 {
        return path;
    }

    let rx = rx.clamp(0.0, w * 0.5);
    let ry = ry.clamp(0.0, h * 0.5);

    if rx <= 1e-12 || ry <= 1e-12 {
        path.move_to(Point::new(x, y));
        path.line_to(Point::new(x + w, y));
        path.line_to(Point::new(x + w, y + h));
        path.line_to(Point::new(x, y + h));
        path.close();
        return path;
    }

    let kx = rx * KAPPA;
    let ky = ry * KAPPA;

    path.move_to(Point::new(x + rx, y));
    if (w - 2.0 * rx) > 1e-12 {
        path.line_to(Point::new(x + w - rx, y));
    }
    // Top-right corner
    path.cubic_to(
        Point::new(x + w - rx + kx, y),
        Point::new(x + w, y + ry - ky),
        Point::new(x + w, y + ry),
    );
    if (h - 2.0 * ry) > 1e-12 {
        path.line_to(Point::new(x + w, y + h - ry));
    }
    // Bottom-right corner
    path.cubic_to(
        Point::new(x + w, y + h - ry + ky),
        Point::new(x + w - rx + kx, y + h),
        Point::new(x + w - rx, y + h),
    );
    if (w - 2.0 * rx) > 1e-12 {
        path.line_to(Point::new(x + rx, y + h));
    }
    // Bottom-left corner
    path.cubic_to(
        Point::new(x + rx - kx, y + h),
        Point::new(x, y + h - ry + ky),
        Point::new(x, y + h - ry),
    );
    if (h - 2.0 * ry) > 1e-12 {
        path.line_to(Point::new(x, y + ry));
    }
    // Top-left corner
    path.cubic_to(
        Point::new(x, y + ry - ky),
        Point::new(x + rx - kx, y),
        Point::new(x + rx, y),
    );
    path.close();
    path
}

/// Converts a circle centered at `(cx, cy)` with radius `r` into a 4-cubic closed `Path`.
pub fn circle_path(cx: f64, cy: f64, r: f64) -> Path {
    ellipse_path(cx, cy, r, r)
}

/// Converts an ellipse centered at `(cx, cy)` with radii `(rx, ry)` into a 4-cubic closed `Path`.
pub fn ellipse_path(cx: f64, cy: f64, rx: f64, ry: f64) -> Path {
    let mut path = Path::new();
    if rx <= 0.0 || ry <= 0.0 {
        return path;
    }
    let kx = rx * KAPPA;
    let ky = ry * KAPPA;

    path.move_to(Point::new(cx + rx, cy));
    path.cubic_to(
        Point::new(cx + rx, cy + ky),
        Point::new(cx + kx, cy + ry),
        Point::new(cx, cy + ry),
    );
    path.cubic_to(
        Point::new(cx - kx, cy + ry),
        Point::new(cx - rx, cy + ky),
        Point::new(cx - rx, cy),
    );
    path.cubic_to(
        Point::new(cx - rx, cy - ky),
        Point::new(cx - kx, cy - ry),
        Point::new(cx, cy - ry),
    );
    path.cubic_to(
        Point::new(cx + kx, cy - ry),
        Point::new(cx + rx, cy - ky),
        Point::new(cx + rx, cy),
    );
    path.close();
    path
}

/// Converts a line segment `(x1, y1) -> (x2, y2)` into an open `Path`.
pub fn line_path(x1: f64, y1: f64, x2: f64, y2: f64) -> Path {
    let mut path = Path::with_capacity(2);
    path.move_to(Point::new(x1, y1));
    path.line_to(Point::new(x2, y2));
    path
}

/// Converts a slice of vertices into a polygon (if `closed`) or polyline `Path`.
pub fn polygon_path(pts: &[Point], closed: bool) -> Path {
    let mut path = Path::with_capacity(pts.len() + usize::from(closed));
    if pts.is_empty() {
        return path;
    }
    path.move_to(pts[0]);
    for &p in &pts[1..] {
        path.line_to(p);
    }
    if closed {
        path.close();
    }
    path
}

/// Creates a star polygon centered at `(cx, cy)` with alternating `r_outer` and `r_inner`
/// radii and `points` tips.
pub fn star_path(cx: f64, cy: f64, r_outer: f64, r_inner: f64, points: usize) -> Path {
    if points < 2 {
        return Path::new();
    }
    let total = points * 2;
    let mut verts = Vec::with_capacity(total);
    let step = PI / (points as f64);
    for i in 0..total {
        let angle = -PI * 0.5 + step * (i as f64);
        let r = if i % 2 == 0 { r_outer } else { r_inner };
        verts.push(Point::new(cx + r * angle.cos(), cy + r * angle.sin()));
    }
    polygon_path(&verts, true)
}

/// Creates a regular convex polygon centered at `(cx, cy)` with circumradius `r` and `sides` sides.
pub fn regular_polygon_path(cx: f64, cy: f64, r: f64, sides: usize) -> Path {
    if sides < 3 {
        return Path::new();
    }
    let mut verts = Vec::with_capacity(sides);
    let step = 2.0 * PI / (sides as f64);
    for i in 0..sides {
        let angle = -PI * 0.5 + step * (i as f64);
        verts.push(Point::new(cx + r * angle.cos(), cy + r * angle.sin()));
    }
    polygon_path(&verts, true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Rect;

    #[test]
    fn primitive_shapes_bbox_and_area() {
        let r = rect_path(10.0, 20.0, 100.0, 50.0, 0.0, 0.0);
        assert_eq!(r.bbox(), Rect::from_xywh(10.0, 20.0, 100.0, 50.0));
        assert!((r.area() - 5000.0).abs() < 1e-9);

        let rr = rect_path(0.0, 0.0, 100.0, 60.0, 10.0, 10.0);
        assert!(rr
            .bbox()
            .approx_eq(Rect::from_xywh(0.0, 0.0, 100.0, 60.0), 1e-9));
        // Rounded rect area = 6000 - (4 - PI) * 100 ≈ 5914.16
        let expected_rr = 6000.0 - (4.0 - PI) * 100.0;
        assert!((rr.area() - expected_rr).abs() < 0.2);

        let c = circle_path(50.0, 50.0, 25.0);
        assert!(c.bbox().approx_eq(Rect::new(25.0, 25.0, 75.0, 75.0), 1e-9));
        assert!((c.area() - PI * 625.0).abs() < 1.0);

        let e = ellipse_path(0.0, 0.0, 30.0, 10.0);
        assert!(e
            .bbox()
            .approx_eq(Rect::new(-30.0, -10.0, 30.0, 10.0), 1e-9));

        let l = line_path(0.0, 0.0, 3.0, 4.0);
        assert!((l.length() - 5.0).abs() < 1e-9);

        let hex = regular_polygon_path(0.0, 0.0, 10.0, 6);
        let expected_hex = 1.5 * 3.0_f64.sqrt() * 100.0;
        assert!((hex.area() - expected_hex).abs() < 1e-9);

        let star = star_path(0.0, 0.0, 20.0, 8.0, 5);
        assert_eq!(star.flatten(0.1)[0].points.len(), 10);
        assert!(star.area() > 0.0);
    }
}
