//! 2D affine transforms matching the SVG `transform` specification.

use std::ops::Mul;

use crate::Point;

/// 2D affine transformation matrix in SVG column convention:
/// ```text
/// x' = a * x + c * y + e
/// y' = b * x + d * y + f
/// ```
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Transform {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub e: f64,
    pub f: f64,
}

impl Default for Transform {
    fn default() -> Self {
        Self::identity()
    }
}

impl Transform {
    /// Identity transform.
    #[inline]
    pub const fn identity() -> Self {
        Self {
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            e: 0.0,
            f: 0.0,
        }
    }

    /// Creates a transform from explicit SVG matrix components `(a, b, c, d, e, f)`.
    #[inline]
    pub const fn new(a: f64, b: f64, c: f64, d: f64, e: f64, f: f64) -> Self {
        Self { a, b, c, d, e, f }
    }

    /// Translation by `(tx, ty)`.
    #[inline]
    pub const fn translate(tx: f64, ty: f64) -> Self {
        Self {
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            e: tx,
            f: ty,
        }
    }

    /// Non-uniform scaling by `(sx, sy)`.
    #[inline]
    pub const fn scale(sx: f64, sy: f64) -> Self {
        Self {
            a: sx,
            b: 0.0,
            c: 0.0,
            d: sy,
            e: 0.0,
            f: 0.0,
        }
    }

    /// Rotation by `deg` degrees around the origin (clockwise in SVG Y-down coordinates).
    #[inline]
    pub fn rotate_deg(deg: f64) -> Self {
        let rad = deg.to_radians();
        let (sin, cos) = rad.sin_cos();
        Self {
            a: cos,
            b: sin,
            c: -sin,
            d: cos,
            e: 0.0,
            f: 0.0,
        }
    }

    /// Rotation by `deg` degrees around pivot `(cx, cy)`.
    #[inline]
    pub fn rotate_around_deg(deg: f64, cx: f64, cy: f64) -> Self {
        Self::translate(cx, cy)
            .concat(Self::rotate_deg(deg))
            .concat(Self::translate(-cx, -cy))
    }

    /// Horizontal skew by `deg` degrees (`x' = x + y * tan(deg)`).
    #[inline]
    pub fn skew_x_deg(deg: f64) -> Self {
        Self {
            a: 1.0,
            b: 0.0,
            c: deg.to_radians().tan(),
            d: 1.0,
            e: 0.0,
            f: 0.0,
        }
    }

    /// Vertical skew by `deg` degrees (`y' = x * tan(deg) + y`).
    #[inline]
    pub fn skew_y_deg(deg: f64) -> Self {
        Self {
            a: 1.0,
            b: deg.to_radians().tan(),
            c: 0.0,
            d: 1.0,
            e: 0.0,
            f: 0.0,
        }
    }

    /// Matrix multiplication in SVG order (`self * other`), so `self.concat(other).apply(p)`
    /// applies `other` first and then `self`.
    #[inline]
    pub fn concat(self, other: Transform) -> Transform {
        Transform {
            a: self.a * other.a + self.c * other.b,
            b: self.b * other.a + self.d * other.b,
            c: self.a * other.c + self.c * other.d,
            d: self.b * other.c + self.d * other.d,
            e: self.a * other.e + self.c * other.f + self.e,
            f: self.b * other.e + self.d * other.f + self.f,
        }
    }

    /// Alias for [`Transform::concat`] (`self * other` in SVG order).
    #[inline]
    pub fn then(self, other: Transform) -> Transform {
        self.concat(other)
    }

    /// Applies the affine transform to a 2D point.
    #[inline]
    pub fn apply(&self, p: Point) -> Point {
        Point::new(
            self.a * p.x + self.c * p.y + self.e,
            self.b * p.x + self.d * p.y + self.f,
        )
    }

    /// Determinant of the linear 2x2 part (`a * d - b * c`).
    #[inline]
    pub fn determinant(&self) -> f64 {
        self.a * self.d - self.b * self.c
    }

    /// Returns the inverse transform, or `None` if singular.
    pub fn invert(&self) -> Option<Transform> {
        let det = self.determinant();
        if !det.is_finite() || det.abs() < 1e-15 {
            return None;
        }
        let inv_det = 1.0 / det;
        Some(Transform {
            a: self.d * inv_det,
            b: -self.b * inv_det,
            c: -self.c * inv_det,
            d: self.a * inv_det,
            e: (self.c * self.f - self.d * self.e) * inv_det,
            f: (self.b * self.e - self.a * self.f) * inv_det,
        })
    }

    /// Returns `true` if this transform is approximately the identity matrix.
    pub fn is_identity(&self) -> bool {
        self.approx_eq(Self::identity(), 1e-12)
    }

    /// Component-wise approximate equality check.
    pub fn approx_eq(&self, other: Transform, eps: f64) -> bool {
        (self.a - other.a).abs() <= eps
            && (self.b - other.b).abs() <= eps
            && (self.c - other.c).abs() <= eps
            && (self.d - other.d).abs() <= eps
            && (self.e - other.e).abs() <= eps
            && (self.f - other.f).abs() <= eps
    }

    /// Parses an SVG `transform` attribute string (`matrix`, `translate`, `scale`, `rotate`,
    /// `skewX`, `skewY`).
    pub fn parse_svg(s: &str) -> Result<Transform, String> {
        let bytes = s.as_bytes();
        let len = bytes.len();
        let mut pos = 0;
        let mut acc = Transform::identity();

        loop {
            skip_ws_and_commas(bytes, &mut pos);
            if pos >= len {
                break;
            }

            let name_start = pos;
            while pos < len && bytes[pos].is_ascii_alphabetic() {
                pos += 1;
            }
            if pos == name_start {
                return Err(format!(
                    "expected transform function name at byte offset {pos}"
                ));
            }
            let name = &s[name_start..pos];

            skip_ws(bytes, &mut pos);
            if pos >= len || bytes[pos] != b'(' {
                return Err(format!(
                    "expected '(' after transform '{name}' at byte offset {pos}"
                ));
            }
            pos += 1; // consume '('

            let mut args = Vec::new();
            loop {
                skip_ws(bytes, &mut pos);
                if pos >= len {
                    return Err(format!("unterminated '(' in transform '{name}'"));
                }
                if bytes[pos] == b')' {
                    pos += 1;
                    break;
                }
                if !args.is_empty() && bytes[pos] == b',' {
                    pos += 1;
                    skip_ws(bytes, &mut pos);
                }
                let val = parse_number(s, &mut pos)?;
                args.push(val);
            }

            let t = match name {
                "matrix" => {
                    if args.len() != 6 {
                        return Err(format!("matrix() expects 6 arguments, got {}", args.len()));
                    }
                    Transform::new(args[0], args[1], args[2], args[3], args[4], args[5])
                }
                "translate" => match args.len() {
                    1 => Transform::translate(args[0], 0.0),
                    2 => Transform::translate(args[0], args[1]),
                    n => return Err(format!("translate() expects 1 or 2 arguments, got {n}")),
                },
                "scale" => match args.len() {
                    1 => Transform::scale(args[0], args[0]),
                    2 => Transform::scale(args[0], args[1]),
                    n => return Err(format!("scale() expects 1 or 2 arguments, got {n}")),
                },
                "rotate" => match args.len() {
                    1 => Transform::rotate_deg(args[0]),
                    3 => Transform::rotate_around_deg(args[0], args[1], args[2]),
                    n => return Err(format!("rotate() expects 1 or 3 arguments, got {n}")),
                },
                "skewX" => {
                    if args.len() != 1 {
                        return Err(format!("skewX() expects 1 argument, got {}", args.len()));
                    }
                    Transform::skew_x_deg(args[0])
                }
                "skewY" => {
                    if args.len() != 1 {
                        return Err(format!("skewY() expects 1 argument, got {}", args.len()));
                    }
                    Transform::skew_y_deg(args[0])
                }
                other => return Err(format!("unknown SVG transform function '{other}'")),
            };

            acc = acc.concat(t);
        }

        Ok(acc)
    }

    /// Formats the transform as a compact SVG `transform` attribute value.
    pub fn to_svg_string(&self) -> String {
        const EPS: f64 = 1e-12;
        if self.is_identity() {
            return "matrix(1 0 0 1 0 0)".to_string();
        }
        if (self.a - 1.0).abs() <= EPS
            && self.b.abs() <= EPS
            && self.c.abs() <= EPS
            && (self.d - 1.0).abs() <= EPS
        {
            if self.f.abs() <= EPS {
                return format!("translate({})", fmt_num(self.e, 6));
            }
            return format!("translate({} {})", fmt_num(self.e, 6), fmt_num(self.f, 6));
        }
        if self.b.abs() <= EPS && self.c.abs() <= EPS && self.e.abs() <= EPS && self.f.abs() <= EPS
        {
            if (self.a - self.d).abs() <= EPS {
                return format!("scale({})", fmt_num(self.a, 6));
            }
            return format!("scale({} {})", fmt_num(self.a, 6), fmt_num(self.d, 6));
        }
        format!(
            "matrix({} {} {} {} {} {})",
            fmt_num(self.a, 6),
            fmt_num(self.b, 6),
            fmt_num(self.c, 6),
            fmt_num(self.d, 6),
            fmt_num(self.e, 6),
            fmt_num(self.f, 6)
        )
    }
}

impl Mul for Transform {
    type Output = Transform;
    #[inline]
    fn mul(self, rhs: Transform) -> Transform {
        self.concat(rhs)
    }
}

fn skip_ws(bytes: &[u8], pos: &mut usize) {
    while *pos < bytes.len() && bytes[*pos].is_ascii_whitespace() {
        *pos += 1;
    }
}

fn skip_ws_and_commas(bytes: &[u8], pos: &mut usize) {
    while *pos < bytes.len() && (bytes[*pos].is_ascii_whitespace() || bytes[*pos] == b',') {
        *pos += 1;
    }
}

pub(crate) fn parse_number(s: &str, pos: &mut usize) -> Result<f64, String> {
    let bytes = s.as_bytes();
    let len = bytes.len();
    let start = *pos;

    if *pos < len && (bytes[*pos] == b'+' || bytes[*pos] == b'-') {
        *pos += 1;
    }

    let mut has_digits = false;
    while *pos < len && bytes[*pos].is_ascii_digit() {
        has_digits = true;
        *pos += 1;
    }

    if *pos < len && bytes[*pos] == b'.' {
        *pos += 1;
        while *pos < len && bytes[*pos].is_ascii_digit() {
            has_digits = true;
            *pos += 1;
        }
    }

    if !has_digits {
        return Err(format!("expected number at byte offset {start}"));
    }

    if *pos < len && (bytes[*pos] == b'e' || bytes[*pos] == b'E') {
        let exp_start = *pos;
        *pos += 1;
        if *pos < len && (bytes[*pos] == b'+' || bytes[*pos] == b'-') {
            *pos += 1;
        }
        let mut exp_digits = false;
        while *pos < len && bytes[*pos].is_ascii_digit() {
            exp_digits = true;
            *pos += 1;
        }
        if !exp_digits {
            *pos = exp_start;
        }
    }

    let slice = &s[start..*pos];
    slice
        .parse::<f64>()
        .map_err(|e| format!("invalid float '{slice}' at offset {start}: {e}"))
}

/// Formats a floating-point number with up to `precision` fractional digits,
/// stripping trailing zeroes and normalizing `-0` to `0`.
pub(crate) fn fmt_num(v: f64, precision: usize) -> String {
    if !v.is_finite() {
        return "0".to_string();
    }
    let formatted = format!("{v:.precision$}");
    let trimmed = if formatted.contains('.') {
        formatted.trim_end_matches('0').trim_end_matches('.')
    } else {
        formatted.as_str()
    };
    if trimmed == "-0" || trimmed.is_empty() {
        "0".to_string()
    } else {
        trimmed.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transform_compose_and_invert() {
        let t = Transform::translate(10.0, 20.0)
            .then(Transform::rotate_deg(30.0))
            .then(Transform::scale(2.0, 3.0));
        let inv = t.invert().expect("invertible");
        assert!(t.concat(inv).approx_eq(Transform::identity(), 1e-12));
        assert!(inv.concat(t).approx_eq(Transform::identity(), 1e-12));

        let p = Point::new(7.0, -3.0);
        let q = t.apply(p);
        assert!(inv.apply(q).approx_eq(p, 1e-11));

        assert!(Transform::scale(0.0, 1.0).invert().is_none());
    }

    #[test]
    fn transform_svg_parse_and_roundtrip() {
        let t =
            Transform::parse_svg("translate(10, 20) rotate(90 5 5) scale(2) skewX(15) skewY(-10)")
                .unwrap();
        let expected = Transform::translate(10.0, 20.0)
            .concat(Transform::rotate_around_deg(90.0, 5.0, 5.0))
            .concat(Transform::scale(2.0, 2.0))
            .concat(Transform::skew_x_deg(15.0))
            .concat(Transform::skew_y_deg(-10.0));
        assert!(t.approx_eq(expected, 1e-12));

        let s = t.to_svg_string();
        let reparsed = Transform::parse_svg(&s).unwrap();
        assert!(t.approx_eq(reparsed, 1e-5));

        let m = Transform::parse_svg("matrix(1, 0, 0, 1, 5.5, -2.5)").unwrap();
        assert_eq!(m.to_svg_string(), "translate(5.5 -2.5)");
        assert_eq!(Transform::scale(3.0, 3.0).to_svg_string(), "scale(3)");
        assert_eq!(Transform::parse_svg("").unwrap(), Transform::identity());
    }

    #[test]
    fn transform_svg_errors() {
        assert!(Transform::parse_svg("foo(1)").is_err());
        assert!(Transform::parse_svg("translate(1, 2, 3)").is_err());
        assert!(Transform::parse_svg("rotate(45, 10)").is_err());
        assert!(Transform::parse_svg("scale(1").is_err());
    }
}
