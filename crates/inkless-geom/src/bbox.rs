//! Axis-aligned 2D bounding box (`Rect`).

use crate::{Point, Transform};

/// An axis-aligned 2D bounding rectangle.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Rect {
    pub min_x: f64,
    pub min_y: f64,
    pub max_x: f64,
    pub max_y: f64,
}

impl Default for Rect {
    fn default() -> Self {
        Self::empty()
    }
}

impl Rect {
    /// Returns an empty (uninitialized) bounding box suitable for accumulating points.
    #[inline]
    pub const fn empty() -> Self {
        Self {
            min_x: f64::INFINITY,
            min_y: f64::INFINITY,
            max_x: f64::NEG_INFINITY,
            max_y: f64::NEG_INFINITY,
        }
    }

    /// Creates a rectangle directly from min/max bounds.
    #[inline]
    pub const fn new(min_x: f64, min_y: f64, max_x: f64, max_y: f64) -> Self {
        Self {
            min_x,
            min_y,
            max_x,
            max_y,
        }
    }

    /// Creates a rectangle from origin `(x, y)` and dimensions `(w, h)`.
    /// If `w < 0.0` or `h < 0.0`, the resulting rectangle is empty.
    #[inline]
    pub fn from_xywh(x: f64, y: f64, w: f64, h: f64) -> Self {
        if w < 0.0 || h < 0.0 {
            Self::empty()
        } else {
            Self {
                min_x: x,
                min_y: y,
                max_x: x + w,
                max_y: y + h,
            }
        }
    }

    /// Returns `true` if the rectangle is empty (inverted or non-finite bounds).
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.min_x > self.max_x
            || self.min_y > self.max_y
            || !self.min_x.is_finite()
            || !self.min_y.is_finite()
            || !self.max_x.is_finite()
            || !self.max_y.is_finite()
    }

    /// Width of the rectangle (`0.0` if empty).
    #[inline]
    pub fn width(&self) -> f64 {
        if self.is_empty() {
            0.0
        } else {
            (self.max_x - self.min_x).max(0.0)
        }
    }

    /// Height of the rectangle (`0.0` if empty).
    #[inline]
    pub fn height(&self) -> f64 {
        if self.is_empty() {
            0.0
        } else {
            (self.max_y - self.min_y).max(0.0)
        }
    }

    /// Center point of the rectangle (`Point::ZERO` if empty).
    #[inline]
    pub fn center(&self) -> Point {
        if self.is_empty() {
            Point::ZERO
        } else {
            Point::new(
                0.5 * (self.min_x + self.max_x),
                0.5 * (self.min_y + self.max_y),
            )
        }
    }

    /// Expands this rectangle in-place to include `p`.
    #[inline]
    pub fn include_point(&mut self, p: Point) {
        if !p.x.is_finite() || !p.y.is_finite() {
            return;
        }
        if p.x < self.min_x {
            self.min_x = p.x;
        }
        if p.y < self.min_y {
            self.min_y = p.y;
        }
        if p.x > self.max_x {
            self.max_x = p.x;
        }
        if p.y > self.max_y {
            self.max_y = p.y;
        }
    }

    /// Returns the smallest rectangle containing both `self` and `other`.
    #[inline]
    pub fn union(&self, other: Rect) -> Rect {
        if self.is_empty() {
            return other;
        }
        if other.is_empty() {
            return *self;
        }
        Rect {
            min_x: self.min_x.min(other.min_x),
            min_y: self.min_y.min(other.min_y),
            max_x: self.max_x.max(other.max_x),
            max_y: self.max_y.max(other.max_y),
        }
    }

    /// Returns `true` if `self` and `other` overlap or touch.
    #[inline]
    pub fn intersects(&self, other: Rect) -> bool {
        if self.is_empty() || other.is_empty() {
            return false;
        }
        self.min_x <= other.max_x
            && self.max_x >= other.min_x
            && self.min_y <= other.max_y
            && self.max_y >= other.min_y
    }

    /// Returns `true` if `p` lies inside or on the boundary of `self`.
    #[inline]
    pub fn contains_point(&self, p: Point) -> bool {
        if self.is_empty() {
            return false;
        }
        p.x >= self.min_x && p.x <= self.max_x && p.y >= self.min_y && p.y <= self.max_y
    }

    /// Returns `true` if `other` is completely contained within `self`.
    #[inline]
    pub fn contains_rect(&self, other: Rect) -> bool {
        if self.is_empty() || other.is_empty() {
            return false;
        }
        other.min_x >= self.min_x
            && other.max_x <= self.max_x
            && other.min_y >= self.min_y
            && other.max_y <= self.max_y
    }

    /// Returns a new rectangle expanded on all four sides by `margin`.
    #[inline]
    pub fn expand(&self, margin: f64) -> Rect {
        if self.is_empty() {
            return Rect::empty();
        }
        Rect {
            min_x: self.min_x - margin,
            min_y: self.min_y - margin,
            max_x: self.max_x + margin,
            max_y: self.max_y + margin,
        }
    }

    /// Returns the axis-aligned bounding box of this rectangle after transforming its 4 corners.
    pub fn transform(&self, t: Transform) -> Rect {
        if self.is_empty() {
            return Rect::empty();
        }
        let mut out = Rect::empty();
        out.include_point(t.apply(Point::new(self.min_x, self.min_y)));
        out.include_point(t.apply(Point::new(self.max_x, self.min_y)));
        out.include_point(t.apply(Point::new(self.max_x, self.max_y)));
        out.include_point(t.apply(Point::new(self.min_x, self.max_y)));
        out
    }

    /// Returns `true` if all four bounds are within `eps` of `other`.
    #[inline]
    pub fn approx_eq(&self, other: Rect, eps: f64) -> bool {
        if self.is_empty() && other.is_empty() {
            return true;
        }
        (self.min_x - other.min_x).abs() <= eps
            && (self.min_y - other.min_y).abs() <= eps
            && (self.max_x - other.max_x).abs() <= eps
            && (self.max_y - other.max_y).abs() <= eps
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_basics_and_transform() {
        let mut r = Rect::empty();
        assert!(r.is_empty());
        assert_eq!(r.width(), 0.0);
        assert_eq!(r.height(), 0.0);

        r.include_point(Point::new(10.0, 20.0));
        r.include_point(Point::new(30.0, 50.0));
        assert!(!r.is_empty());
        assert_eq!(r, Rect::from_xywh(10.0, 20.0, 20.0, 30.0));
        assert_eq!(r.center(), Point::new(20.0, 35.0));

        let inner = Rect::from_xywh(15.0, 25.0, 5.0, 5.0);
        assert!(r.contains_rect(inner));
        assert!(r.intersects(inner));
        assert!(!inner.contains_rect(r));

        let expanded = r.expand(5.0);
        assert_eq!(expanded, Rect::from_xywh(5.0, 15.0, 30.0, 40.0));

        let other = Rect::from_xywh(40.0, 0.0, 10.0, 10.0);
        assert!(!r.intersects(other));
        assert_eq!(r.union(other), Rect::new(10.0, 0.0, 50.0, 50.0));

        // Rotating a 2x2 square centered at origin by 45 degrees gives [-sqrt(2), sqrt(2)]
        let sq = Rect::from_xywh(-1.0, -1.0, 2.0, 2.0);
        let rot = sq.transform(Transform::rotate_deg(45.0));
        let s2 = 2.0_f64.sqrt();
        assert!(rot.approx_eq(Rect::new(-s2, -s2, s2, s2), 1e-12));
    }
}
