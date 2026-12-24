//! 2D geometry kernel for `inkless` (pure Rust `std`-only, zero external dependencies).
//!
//! Provides core 2D primitives (`Point`, `Rect`, `Transform`), SVG paths with exact Bezier
//! bounding boxes and W3C elliptical arc parsing, primitive-to-path builders, deterministic
//! planar-arrangement boolean operations, and Inkscape-compatible path operations / LPEs.

pub mod bbox;
pub mod boolean;
pub mod ops;
pub mod path;
pub mod shapes;
pub mod transform;
pub mod vec;

pub use bbox::Rect;
pub use boolean::{boolean_op, BoolOp};
pub use ops::{
    chamfer_corners, fillet_corners, mirror_symmetry, offset_path, powerstroke, simplify_path,
    stroke_to_nonzero_path, stroke_to_path, LineCap, LineJoin,
};
pub use path::{Path, PathCmd, Subpath};
pub use shapes::{
    circle_path, ellipse_path, line_path, polygon_path, rect_path, regular_polygon_path, star_path,
    KAPPA,
};
pub use transform::Transform;
pub use vec::Point;
