//! Geometric sans-serif single-stroke glyph definitions on a normalized em grid.
//!
//! Coordinate system in glyph space (Y-up):
//! - `BASELINE = 0.0`
//! - `X_HEIGHT = 0.52`
//! - `CAP_HEIGHT = 0.72`
//! - `ASCENDER = 0.80` (metric box top; glyph centerlines stay <= 0.75)
//! - `DESCENDER = -0.20` (metric box bottom; glyph centerlines stay >= -0.15)

use std::f64::consts::PI;

pub(crate) const ASCENDER: f64 = 0.80;
pub(crate) const DESCENDER: f64 = -0.20;
pub(crate) const LINE_HEIGHT: f64 = 1.25;
pub(crate) const SPACE_ADVANCE: f64 = 0.30;

/// A single glyph on the normalized 1-em grid (Y-up).
#[derive(Debug, Clone)]
pub(crate) struct Glyph {
    /// Horizontal advance width in em units.
    pub advance: f64,
    /// Open or closed stroke polylines in glyph space (Y-up).
    /// Closed loops have their last point equal to their first point.
    pub strokes: Vec<Vec<(f64, f64)>>,
}

/// Returns the advance width (in em units) for any Unicode scalar value in the given font family.
pub(crate) fn glyph_advance_family(ch: char, family: crate::FontFamily) -> f64 {
    match ch {
        '\t' => SPACE_ADVANCE * 4.0,
        c if (c as u32) < 32 => 0.0,
        _ => glyph_for_char_family(ch, family).advance,
    }
}

/// Looks up the vector glyph for a character in the given font family.
pub(crate) fn glyph_for_char_family(ch: char, family: crate::FontFamily) -> Glyph {
    match family {
        crate::FontFamily::Sans => glyph_for_char(ch),
        crate::FontFamily::Serif => serif_glyph_for_char(ch),
    }
}

/// Looks up the vector glyph for a character (geometric sans-serif).
///
/// Printable ASCII `32..=126` plus common Unicode typographic, mathematical,
/// set-theory, logic, arrow, superscript/subscript, and Greek symbols each have
/// a bespoke geometric sans-serif glyph. Control characters return empty
/// zero-width glyphs (except `\t` which advances 4 spaces). Unsupported Unicode
/// characters fall back to the `.notdef` box glyph.
pub(crate) fn glyph_for_char(ch: char) -> Glyph {
    match ch {
        '\t' => Glyph {
            advance: SPACE_ADVANCE * 4.0,
            strokes: Vec::new(),
        },
        c if (c as u32) < 32 => Glyph {
            advance: 0.0,
            strokes: Vec::new(),
        },
        ' ' => Glyph {
            advance: SPACE_ADVANCE,
            strokes: Vec::new(),
        },

        // --- Punctuation & symbols 33..=47 ---
        '!' => Glyph {
            advance: 0.28,
            strokes: vec![line(0.14, 0.72, 0.14, 0.20), dot(0.14, 0.03)],
        },
        '"' => Glyph {
            advance: 0.38,
            strokes: vec![line(0.13, 0.72, 0.13, 0.52), line(0.25, 0.72, 0.25, 0.52)],
        },
        '#' => Glyph {
            advance: 0.62,
            strokes: vec![
                line(0.24, 0.68, 0.16, 0.04),
                line(0.46, 0.68, 0.38, 0.04),
                line(0.09, 0.46, 0.54, 0.46),
                line(0.07, 0.24, 0.52, 0.24),
            ],
        },
        '$' => {
            let mut s = arc(0.29, 0.50, 0.18, 0.15, 22.0, 270.0, 16);
            extend(&mut s, arc(0.29, 0.20, 0.19, 0.15, 90.0, -155.0, 16));
            Glyph {
                advance: 0.58,
                strokes: vec![s, line(0.29, 0.74, 0.29, -0.05)],
            }
        }
        '%' => Glyph {
            advance: 0.76,
            strokes: vec![
                line(0.16, 0.02, 0.60, 0.70),
                ellipse(0.20, 0.58, 0.10, 0.11, 20),
                ellipse(0.56, 0.14, 0.10, 0.11, 20),
            ],
        },
        '&' => {
            let mut stroke = vec![(0.56, 0.0)];
            extend(&mut stroke, arc(0.30, 0.56, 0.13, 0.16, 210.0, -50.0, 20));
            let last = *stroke.last().unwrap();
            let bowl_start_angle = 152.0_f64.to_radians();
            let bowl_start = (
                0.27 + 0.18 * bowl_start_angle.cos(),
                0.19 + 0.19 * bowl_start_angle.sin(),
            );
            extend(
                &mut stroke,
                cubic(last, (0.30, 0.36), (0.18, 0.35), bowl_start, 8),
            );
            extend(&mut stroke, arc(0.27, 0.19, 0.18, 0.19, 152.0, 335.0, 20));
            stroke.push((0.56, 0.30));
            Glyph {
                advance: 0.66,
                strokes: vec![stroke],
            }
        }
        '\'' => Glyph {
            advance: 0.24,
            strokes: vec![line(0.12, 0.72, 0.12, 0.52)],
        },
        '(' => Glyph {
            advance: 0.34,
            strokes: vec![arc(0.38, 0.32, 0.26, 0.52, 134.0, 226.0, 18)],
        },
        ')' => Glyph {
            advance: 0.34,
            strokes: vec![arc(-0.04, 0.32, 0.26, 0.52, 46.0, -46.0, 18)],
        },
        '*' => {
            let cx = 0.24;
            let cy = 0.52;
            let r = 0.15;
            let dx = r * (30.0_f64.to_radians()).cos();
            let dy = r * (30.0_f64.to_radians()).sin();
            Glyph {
                advance: 0.48,
                strokes: vec![
                    line(cx, cy - r, cx, cy + r),
                    line(cx - dx, cy - dy, cx + dx, cy + dy),
                    line(cx - dx, cy + dy, cx + dx, cy - dy),
                ],
            }
        }
        '+' => Glyph {
            advance: 0.58,
            strokes: vec![line(0.10, 0.34, 0.48, 0.34), line(0.29, 0.15, 0.29, 0.53)],
        },
        ',' => Glyph {
            advance: 0.28,
            strokes: vec![cubic(
                (0.15, 0.05),
                (0.15, -0.01),
                (0.13, -0.06),
                (0.09, -0.10),
                6,
            )],
        },
        '-' => Glyph {
            advance: 0.42,
            strokes: vec![line(0.09, 0.32, 0.33, 0.32)],
        },
        '.' => Glyph {
            advance: 0.28,
            strokes: vec![dot(0.14, 0.03)],
        },
        '/' => Glyph {
            advance: 0.42,
            strokes: vec![line(0.08, -0.04, 0.34, 0.74)],
        },

        // --- Digits 48..=57 ---
        '0' => Glyph {
            advance: 0.58,
            strokes: vec![ellipse(0.29, 0.36, 0.20, 0.36, 32)],
        },
        '1' => Glyph {
            advance: 0.46,
            strokes: vec![
                vec![(0.12, 0.58), (0.25, 0.72), (0.25, 0.0)],
                line(0.11, 0.0, 0.39, 0.0),
            ],
        },
        '2' => {
            let mut s = arc(0.28, 0.53, 0.18, 0.19, 160.0, -32.0, 18);
            s.push((0.09, 0.0));
            s.push((0.47, 0.0));
            Glyph {
                advance: 0.56,
                strokes: vec![s],
            }
        }
        '3' => {
            let mut top = arc(0.27, 0.545, 0.17, 0.175, 155.0, -90.0, 18);
            top.push((0.21, 0.37));
            let mut bot = vec![(0.21, 0.37)];
            extend(&mut bot, arc(0.27, 0.185, 0.19, 0.185, 90.0, -155.0, 18));
            Glyph {
                advance: 0.56,
                strokes: vec![top, bot],
            }
        }
        '4' => Glyph {
            advance: 0.58,
            strokes: vec![vec![(0.39, 0.0), (0.39, 0.72), (0.08, 0.24), (0.50, 0.24)]],
        },
        '5' => {
            let mut s = vec![(0.45, 0.72), (0.13, 0.72), (0.11, 0.40)];
            extend(&mut s, arc(0.27, 0.22, 0.19, 0.22, 132.0, -155.0, 22));
            Glyph {
                advance: 0.56,
                strokes: vec![s],
            }
        }
        '6' => {
            let mut top = arc(0.30, 0.36, 0.20, 0.36, 48.0, 180.0, 16);
            top.push((0.10, 0.21));
            Glyph {
                advance: 0.56,
                strokes: vec![top, ellipse(0.28, 0.21, 0.18, 0.21, 28)],
            }
        }
        '7' => Glyph {
            advance: 0.54,
            strokes: vec![vec![(0.08, 0.72), (0.46, 0.72), (0.20, 0.0)]],
        },
        '8' => Glyph {
            advance: 0.56,
            strokes: vec![
                ellipse(0.28, 0.55, 0.16, 0.17, 26),
                ellipse(0.28, 0.19, 0.19, 0.19, 28),
            ],
        },
        '9' => {
            let mut tail = vec![(0.46, 0.51)];
            extend(&mut tail, arc(0.26, 0.36, 0.20, 0.36, 0.0, -132.0, 16));
            Glyph {
                advance: 0.56,
                strokes: vec![ellipse(0.28, 0.51, 0.18, 0.21, 28), tail],
            }
        }

        // --- Punctuation & symbols 58..=64 ---
        ':' => Glyph {
            advance: 0.28,
            strokes: vec![dot(0.14, 0.44), dot(0.14, 0.04)],
        },
        ';' => Glyph {
            advance: 0.28,
            strokes: vec![
                dot(0.14, 0.44),
                cubic((0.15, 0.05), (0.15, -0.01), (0.13, -0.06), (0.09, -0.10), 6),
            ],
        },
        '<' => Glyph {
            advance: 0.58,
            strokes: vec![vec![(0.46, 0.54), (0.12, 0.34), (0.46, 0.14)]],
        },
        '=' => Glyph {
            advance: 0.58,
            strokes: vec![line(0.10, 0.44, 0.48, 0.44), line(0.10, 0.24, 0.48, 0.24)],
        },
        '>' => Glyph {
            advance: 0.58,
            strokes: vec![vec![(0.12, 0.54), (0.46, 0.34), (0.12, 0.14)]],
        },
        '?' => {
            let mut hook = arc(0.27, 0.55, 0.17, 0.17, 165.0, -45.0, 18);
            let last = *hook.last().unwrap();
            extend(
                &mut hook,
                cubic(last, (0.33, 0.37), (0.27, 0.36), (0.27, 0.28), 8),
            );
            hook.push((0.27, 0.21));
            Glyph {
                advance: 0.54,
                strokes: vec![hook, dot(0.27, 0.03)],
            }
        }
        '@' => {
            let mut spiral = vec![(0.515, 0.505), (0.515, 0.27)];
            extend(&mut spiral, arc(0.61, 0.27, 0.095, 0.07, 180.0, 360.0, 12));
            spiral.push((0.705, 0.36));
            extend(&mut spiral, arc(0.405, 0.36, 0.30, 0.36, 0.0, 315.0, 32));
            Glyph {
                advance: 0.82,
                strokes: vec![ellipse(0.39, 0.36, 0.125, 0.145, 24), spiral],
            }
        }

        // --- Uppercase A..=Z (65..=90) ---
        'A' => Glyph {
            advance: 0.62,
            strokes: vec![
                vec![(0.08, 0.0), (0.31, 0.72), (0.54, 0.0)],
                line(0.16, 0.24, 0.46, 0.24),
            ],
        },
        'B' => {
            let mut top = vec![(0.10, 0.72), (0.35, 0.72)];
            extend(&mut top, arc(0.35, 0.55, 0.14, 0.17, 90.0, -90.0, 16));
            top.push((0.10, 0.38));

            let mut bot = vec![(0.10, 0.38), (0.37, 0.38)];
            extend(&mut bot, arc(0.37, 0.19, 0.16, 0.19, 90.0, -90.0, 16));
            bot.push((0.10, 0.0));

            Glyph {
                advance: 0.62,
                strokes: vec![line(0.10, 0.0, 0.10, 0.72), top, bot],
            }
        }
        'C' => Glyph {
            advance: 0.62,
            strokes: vec![arc(0.34, 0.36, 0.24, 0.36, 38.0, 322.0, 26)],
        },
        'D' => {
            let mut bowl = vec![(0.10, 0.72), (0.26, 0.72)];
            extend(&mut bowl, arc(0.26, 0.36, 0.28, 0.36, 90.0, -90.0, 22));
            bowl.push((0.10, 0.0));
            Glyph {
                advance: 0.64,
                strokes: vec![line(0.10, 0.0, 0.10, 0.72), bowl],
            }
        }
        'E' => Glyph {
            advance: 0.56,
            strokes: vec![
                vec![(0.47, 0.72), (0.10, 0.72), (0.10, 0.0), (0.48, 0.0)],
                line(0.10, 0.37, 0.42, 0.37),
            ],
        },
        'F' => Glyph {
            advance: 0.54,
            strokes: vec![
                vec![(0.46, 0.72), (0.10, 0.72), (0.10, 0.0)],
                line(0.10, 0.37, 0.41, 0.37),
            ],
        },
        'G' => Glyph {
            advance: 0.66,
            strokes: vec![
                arc(0.34, 0.36, 0.24, 0.36, 38.0, 358.0, 28),
                line(0.36, 0.35, 0.58, 0.35),
            ],
        },
        'H' => Glyph {
            advance: 0.64,
            strokes: vec![
                line(0.10, 0.0, 0.10, 0.72),
                line(0.54, 0.0, 0.54, 0.72),
                line(0.10, 0.37, 0.54, 0.37),
            ],
        },
        'I' => Glyph {
            advance: 0.36,
            strokes: vec![
                line(0.18, 0.0, 0.18, 0.72),
                line(0.09, 0.72, 0.27, 0.72),
                line(0.09, 0.0, 0.27, 0.0),
            ],
        },
        'J' => {
            let mut s = vec![(0.38, 0.72)];
            extend(&mut s, arc(0.23, 0.18, 0.15, 0.18, 0.0, -170.0, 18));
            Glyph {
                advance: 0.48,
                strokes: vec![s],
            }
        }
        'K' => Glyph {
            advance: 0.60,
            strokes: vec![
                line(0.10, 0.0, 0.10, 0.72),
                line(0.51, 0.72, 0.10, 0.28),
                line(0.23, 0.42, 0.52, 0.0),
            ],
        },
        'L' => Glyph {
            advance: 0.52,
            strokes: vec![vec![(0.10, 0.72), (0.10, 0.0), (0.45, 0.0)]],
        },
        'M' => Glyph {
            advance: 0.78,
            strokes: vec![vec![
                (0.10, 0.0),
                (0.10, 0.72),
                (0.39, 0.16),
                (0.68, 0.72),
                (0.68, 0.0),
            ]],
        },
        'N' => Glyph {
            advance: 0.64,
            strokes: vec![vec![(0.10, 0.0), (0.10, 0.72), (0.54, 0.0), (0.54, 0.72)]],
        },
        'O' => Glyph {
            advance: 0.68,
            strokes: vec![ellipse(0.34, 0.36, 0.25, 0.36, 32)],
        },
        'P' => {
            let mut bowl = vec![(0.10, 0.72), (0.33, 0.72)];
            extend(&mut bowl, arc(0.33, 0.53, 0.17, 0.19, 90.0, -90.0, 18));
            bowl.push((0.10, 0.34));
            Glyph {
                advance: 0.58,
                strokes: vec![line(0.10, 0.0, 0.10, 0.72), bowl],
            }
        }
        'Q' => Glyph {
            advance: 0.68,
            strokes: vec![
                ellipse(0.34, 0.36, 0.25, 0.36, 32),
                line(0.41, 0.16, 0.60, -0.04),
            ],
        },
        'R' => {
            let mut bowl = vec![(0.10, 0.72), (0.33, 0.72)];
            extend(&mut bowl, arc(0.33, 0.53, 0.18, 0.19, 90.0, -90.0, 18));
            bowl.push((0.10, 0.34));
            Glyph {
                advance: 0.60,
                strokes: vec![
                    line(0.10, 0.0, 0.10, 0.72),
                    bowl,
                    line(0.33, 0.34, 0.52, 0.0),
                ],
            }
        }
        'S' => {
            let mut s = arc(0.29, 0.545, 0.185, 0.175, 25.0, 270.0, 18);
            extend(&mut s, arc(0.29, 0.185, 0.20, 0.185, 90.0, -155.0, 18));
            Glyph {
                advance: 0.58,
                strokes: vec![s],
            }
        }
        'T' => Glyph {
            advance: 0.56,
            strokes: vec![line(0.06, 0.72, 0.50, 0.72), line(0.28, 0.72, 0.28, 0.0)],
        },
        'U' => {
            let mut s = vec![(0.10, 0.72)];
            extend(&mut s, arc(0.32, 0.24, 0.22, 0.24, 180.0, 360.0, 20));
            s.push((0.54, 0.72));
            Glyph {
                advance: 0.64,
                strokes: vec![s],
            }
        }
        'V' => Glyph {
            advance: 0.60,
            strokes: vec![vec![(0.07, 0.72), (0.30, 0.0), (0.53, 0.72)]],
        },
        'W' => Glyph {
            advance: 0.82,
            strokes: vec![vec![
                (0.07, 0.72),
                (0.22, 0.0),
                (0.41, 0.56),
                (0.60, 0.0),
                (0.75, 0.72),
            ]],
        },
        'X' => Glyph {
            advance: 0.60,
            strokes: vec![line(0.09, 0.72, 0.51, 0.0), line(0.51, 0.72, 0.09, 0.0)],
        },
        'Y' => Glyph {
            advance: 0.58,
            strokes: vec![
                vec![(0.08, 0.72), (0.29, 0.36), (0.50, 0.72)],
                line(0.29, 0.36, 0.29, 0.0),
            ],
        },
        'Z' => Glyph {
            advance: 0.56,
            strokes: vec![vec![(0.08, 0.72), (0.48, 0.72), (0.08, 0.0), (0.48, 0.0)]],
        },

        // --- Punctuation & symbols 91..=96 ---
        '[' => Glyph {
            advance: 0.34,
            strokes: vec![vec![
                (0.25, 0.73),
                (0.12, 0.73),
                (0.12, -0.08),
                (0.25, -0.08),
            ]],
        },
        '\\' => Glyph {
            advance: 0.42,
            strokes: vec![line(0.08, 0.74, 0.34, -0.04)],
        },
        ']' => Glyph {
            advance: 0.34,
            strokes: vec![vec![
                (0.09, 0.73),
                (0.22, 0.73),
                (0.22, -0.08),
                (0.09, -0.08),
            ]],
        },
        '^' => Glyph {
            advance: 0.52,
            strokes: vec![vec![(0.10, 0.48), (0.26, 0.72), (0.42, 0.48)]],
        },
        '_' => Glyph {
            advance: 0.56,
            strokes: vec![line(0.04, -0.10, 0.52, -0.10)],
        },
        '`' => Glyph {
            advance: 0.34,
            strokes: vec![line(0.11, 0.73, 0.22, 0.59)],
        },

        // --- Lowercase a..=z (97..=122) ---
        'a' => Glyph {
            advance: 0.54,
            strokes: vec![
                ellipse(0.27, 0.26, 0.18, 0.26, 28),
                line(0.45, 0.52, 0.45, 0.0),
            ],
        },
        'b' => Glyph {
            advance: 0.56,
            strokes: vec![
                line(0.10, 0.74, 0.10, 0.0),
                ellipse(0.29, 0.26, 0.19, 0.26, 28),
            ],
        },
        'c' => Glyph {
            advance: 0.50,
            strokes: vec![arc(0.28, 0.26, 0.19, 0.26, 42.0, 318.0, 22)],
        },
        'd' => Glyph {
            advance: 0.56,
            strokes: vec![
                line(0.46, 0.74, 0.46, 0.0),
                ellipse(0.27, 0.26, 0.19, 0.26, 28),
            ],
        },
        'e' => {
            let mut s = vec![(0.09, 0.28)];
            extend(&mut s, arc(0.275, 0.26, 0.185, 0.26, 4.0, 322.0, 24));
            Glyph {
                advance: 0.54,
                strokes: vec![s],
            }
        }
        'f' => {
            let mut s = vec![(0.17, 0.0)];
            extend(&mut s, arc(0.26, 0.60, 0.09, 0.14, 180.0, 65.0, 12));
            Glyph {
                advance: 0.34,
                strokes: vec![s, line(0.06, 0.50, 0.30, 0.50)],
            }
        }
        'g' => {
            let mut tail = vec![(0.46, 0.52)];
            extend(&mut tail, arc(0.28, -0.01, 0.18, 0.14, 0.0, -155.0, 16));
            Glyph {
                advance: 0.56,
                strokes: vec![ellipse(0.27, 0.26, 0.19, 0.26, 28), tail],
            }
        }
        'h' => {
            let mut arch = arc(0.27, 0.34, 0.17, 0.18, 180.0, 0.0, 16);
            arch.push((0.44, 0.0));
            Glyph {
                advance: 0.54,
                strokes: vec![line(0.10, 0.74, 0.10, 0.0), arch],
            }
        }
        'i' => Glyph {
            advance: 0.24,
            strokes: vec![line(0.12, 0.0, 0.12, 0.52), dot(0.12, 0.67)],
        },
        'j' => {
            let mut stem = vec![(0.18, 0.52)];
            extend(&mut stem, arc(0.09, -0.02, 0.09, 0.13, 0.0, -135.0, 12));
            Glyph {
                advance: 0.28,
                strokes: vec![stem, dot(0.18, 0.67)],
            }
        }
        'k' => Glyph {
            advance: 0.52,
            strokes: vec![
                line(0.10, 0.74, 0.10, 0.0),
                line(0.43, 0.52, 0.10, 0.21),
                line(0.22, 0.32, 0.45, 0.0),
            ],
        },
        'l' => Glyph {
            advance: 0.24,
            strokes: vec![line(0.12, 0.74, 0.12, 0.0)],
        },
        'm' => {
            let mut a1 = arc(0.25, 0.35, 0.15, 0.17, 180.0, 0.0, 14);
            a1.push((0.40, 0.0));
            let mut a2 = arc(0.54, 0.35, 0.14, 0.17, 180.0, 0.0, 14);
            a2.push((0.68, 0.0));
            Glyph {
                advance: 0.78,
                strokes: vec![line(0.10, 0.52, 0.10, 0.0), a1, a2],
            }
        }
        'n' => {
            let mut arch = arc(0.27, 0.34, 0.17, 0.18, 180.0, 0.0, 16);
            arch.push((0.44, 0.0));
            Glyph {
                advance: 0.54,
                strokes: vec![line(0.10, 0.52, 0.10, 0.0), arch],
            }
        }
        'o' => Glyph {
            advance: 0.56,
            strokes: vec![ellipse(0.28, 0.26, 0.19, 0.26, 28)],
        },
        'p' => Glyph {
            advance: 0.56,
            strokes: vec![
                line(0.10, 0.52, 0.10, -0.15),
                ellipse(0.29, 0.26, 0.19, 0.26, 28),
            ],
        },
        'q' => Glyph {
            advance: 0.56,
            strokes: vec![
                line(0.46, 0.52, 0.46, -0.15),
                ellipse(0.27, 0.26, 0.19, 0.26, 28),
            ],
        },
        'r' => Glyph {
            advance: 0.36,
            strokes: vec![
                line(0.10, 0.52, 0.10, 0.0),
                arc(0.26, 0.33, 0.16, 0.19, 180.0, 72.0, 12),
            ],
        },
        's' => {
            let mut s = arc(0.24, 0.39, 0.145, 0.13, 25.0, 270.0, 16);
            extend(&mut s, arc(0.24, 0.13, 0.16, 0.13, 90.0, -155.0, 16));
            Glyph {
                advance: 0.48,
                strokes: vec![s],
            }
        }
        't' => {
            let mut stem = vec![(0.17, 0.68)];
            extend(&mut stem, arc(0.26, 0.10, 0.09, 0.10, 180.0, 285.0, 10));
            Glyph {
                advance: 0.36,
                strokes: vec![stem, line(0.06, 0.50, 0.30, 0.50)],
            }
        }
        'u' => {
            let mut cup = vec![(0.10, 0.52)];
            extend(&mut cup, arc(0.27, 0.18, 0.17, 0.18, 180.0, 360.0, 16));
            cup.push((0.44, 0.52));
            Glyph {
                advance: 0.54,
                strokes: vec![cup, line(0.44, 0.52, 0.44, 0.0)],
            }
        }
        'v' => Glyph {
            advance: 0.50,
            strokes: vec![vec![(0.07, 0.52), (0.25, 0.0), (0.43, 0.52)]],
        },
        'w' => Glyph {
            advance: 0.74,
            strokes: vec![vec![
                (0.07, 0.52),
                (0.20, 0.0),
                (0.37, 0.42),
                (0.54, 0.0),
                (0.67, 0.52),
            ]],
        },
        'x' => Glyph {
            advance: 0.50,
            strokes: vec![line(0.08, 0.52, 0.42, 0.0), line(0.42, 0.52, 0.08, 0.0)],
        },
        'y' => Glyph {
            advance: 0.50,
            strokes: vec![line(0.07, 0.52, 0.25, 0.0), line(0.43, 0.52, 0.198, -0.15)],
        },
        'z' => Glyph {
            advance: 0.48,
            strokes: vec![vec![(0.08, 0.52), (0.40, 0.52), (0.08, 0.0), (0.40, 0.0)]],
        },

        // --- Punctuation & symbols 123..=126 ---
        '{' => {
            let mut s = arc(0.28, 0.63, 0.09, 0.10, 90.0, 180.0, 8);
            extend(&mut s, arc(0.10, 0.42, 0.09, 0.095, 0.0, -90.0, 8));
            extend(&mut s, arc(0.10, 0.23, 0.09, 0.095, 90.0, 0.0, 8));
            extend(&mut s, arc(0.28, 0.02, 0.09, 0.10, 180.0, 270.0, 8));
            Glyph {
                advance: 0.38,
                strokes: vec![s],
            }
        }
        '|' => Glyph {
            advance: 0.28,
            strokes: vec![line(0.14, 0.75, 0.14, -0.12)],
        },
        '}' => {
            let mut s = arc(0.10, 0.63, 0.09, 0.10, 90.0, 0.0, 8);
            extend(&mut s, arc(0.28, 0.42, 0.09, 0.095, 180.0, 270.0, 8));
            extend(&mut s, arc(0.28, 0.23, 0.09, 0.095, 90.0, 180.0, 8));
            extend(&mut s, arc(0.10, 0.02, 0.09, 0.10, 0.0, -90.0, 8));
            Glyph {
                advance: 0.38,
                strokes: vec![s],
            }
        }
        '~' => {
            let steps = 20;
            let mut pts = Vec::with_capacity(steps + 1);
            for i in 0..=steps {
                let t = i as f64 / steps as f64;
                let x = 0.09 + 0.40 * t;
                let y = 0.35 + 0.075 * (2.0 * PI * t).sin();
                pts.push((x, y));
            }
            Glyph {
                advance: 0.58,
                strokes: vec![pts],
            }
        }

        // --- Typographic punctuation, dashes, dots & quotes ---
        '\u{2013}' => Glyph {
            // EN DASH –
            advance: 0.56,
            strokes: vec![line(0.08, 0.32, 0.48, 0.32)],
        },
        '\u{2014}' => Glyph {
            // EM DASH —
            advance: 0.86,
            strokes: vec![line(0.06, 0.32, 0.80, 0.32)],
        },
        '\u{2212}' => Glyph {
            // MINUS SIGN −
            advance: 0.58,
            strokes: vec![line(0.10, 0.34, 0.48, 0.34)],
        },
        '\u{00B7}' => Glyph {
            // MIDDLE DOT ·
            advance: 0.30,
            strokes: vec![dot(0.15, 0.34)],
        },
        '\u{2022}' => Glyph {
            // BULLET •
            advance: 0.40,
            strokes: vec![ellipse(0.20, 0.34, 0.08, 0.08, 16)],
        },
        '\u{2026}' => Glyph {
            // HORIZONTAL ELLIPSIS …
            advance: 0.72,
            strokes: vec![dot(0.14, 0.03), dot(0.36, 0.03), dot(0.58, 0.03)],
        },
        '\u{2018}' => Glyph {
            // LEFT SINGLE QUOTATION MARK ‘
            advance: 0.26,
            strokes: vec![cubic(
                (0.15, 0.72),
                (0.11, 0.67),
                (0.10, 0.60),
                (0.13, 0.52),
                6,
            )],
        },
        '\u{2019}' => Glyph {
            // RIGHT SINGLE QUOTATION MARK ’
            advance: 0.26,
            strokes: vec![cubic(
                (0.13, 0.72),
                (0.16, 0.65),
                (0.15, 0.58),
                (0.10, 0.52),
                6,
            )],
        },
        '\u{201C}' => Glyph {
            // LEFT DOUBLE QUOTATION MARK “
            advance: 0.42,
            strokes: vec![
                cubic((0.16, 0.72), (0.12, 0.67), (0.11, 0.60), (0.14, 0.52), 6),
                cubic((0.31, 0.72), (0.27, 0.67), (0.26, 0.60), (0.29, 0.52), 6),
            ],
        },
        '\u{201D}' => Glyph {
            // RIGHT DOUBLE QUOTATION MARK ”
            advance: 0.42,
            strokes: vec![
                cubic((0.14, 0.72), (0.17, 0.65), (0.16, 0.58), (0.11, 0.52), 6),
                cubic((0.29, 0.72), (0.32, 0.65), (0.31, 0.58), (0.26, 0.52), 6),
            ],
        },
        '\u{00B0}' => Glyph {
            // DEGREE SIGN °
            advance: 0.38,
            strokes: vec![ellipse(0.19, 0.61, 0.095, 0.095, 20)],
        },
        '\u{0100}' => Glyph {
            // LATIN CAPITAL LETTER A WITH MACRON Ā (e.g. Ā_TM)
            advance: 0.62,
            strokes: vec![
                vec![(0.08, 0.0), (0.31, 0.60), (0.54, 0.0)],
                line(0.16, 0.21, 0.46, 0.21),
                line(0.13, 0.73, 0.49, 0.73),
            ],
        },

        // --- Set theory & complexity relations ---
        '\u{2282}' => {
            // SUBSET OF ⊂
            let mut s = vec![(0.49, 0.53)];
            extend(&mut s, arc(0.28, 0.34, 0.18, 0.19, 90.0, 270.0, 16));
            s.push((0.49, 0.15));
            Glyph {
                advance: 0.60,
                strokes: vec![s],
            }
        }
        '\u{2286}' => {
            // SUBSET OF OR EQUAL TO ⊆
            let mut s = vec![(0.49, 0.58)];
            extend(&mut s, arc(0.28, 0.40, 0.18, 0.18, 90.0, 270.0, 16));
            s.push((0.49, 0.22));
            Glyph {
                advance: 0.60,
                strokes: vec![s, line(0.10, 0.09, 0.49, 0.09)],
            }
        }
        '\u{228A}' => {
            // SUBSET OF WITH NOT EQUAL TO ⊊ (strict subset)
            let mut s = vec![(0.49, 0.59)];
            extend(&mut s, arc(0.28, 0.41, 0.18, 0.18, 90.0, 270.0, 16));
            s.push((0.49, 0.23));
            Glyph {
                advance: 0.60,
                strokes: vec![
                    s,
                    line(0.10, 0.09, 0.49, 0.09),
                    line(0.24, -0.02, 0.37, 0.19),
                ],
            }
        }
        '\u{2283}' => {
            // SUPERSET OF ⊃
            let mut s = vec![(0.11, 0.53)];
            extend(&mut s, arc(0.32, 0.34, 0.18, 0.19, 90.0, -90.0, 16));
            s.push((0.11, 0.15));
            Glyph {
                advance: 0.60,
                strokes: vec![s],
            }
        }
        '\u{2287}' => {
            // SUPERSET OF OR EQUAL TO ⊇
            let mut s = vec![(0.11, 0.58)];
            extend(&mut s, arc(0.32, 0.40, 0.18, 0.18, 90.0, -90.0, 16));
            s.push((0.11, 0.22));
            Glyph {
                advance: 0.60,
                strokes: vec![s, line(0.11, 0.09, 0.50, 0.09)],
            }
        }
        '\u{228B}' => {
            // SUPERSET OF WITH NOT EQUAL TO ⊋
            let mut s = vec![(0.11, 0.59)];
            extend(&mut s, arc(0.32, 0.41, 0.18, 0.18, 90.0, -90.0, 16));
            s.push((0.11, 0.23));
            Glyph {
                advance: 0.60,
                strokes: vec![
                    s,
                    line(0.11, 0.09, 0.50, 0.09),
                    line(0.24, -0.02, 0.37, 0.19),
                ],
            }
        }
        '\u{2208}' => {
            // ELEMENT OF ∈
            let mut s = vec![(0.49, 0.54)];
            extend(&mut s, arc(0.29, 0.34, 0.18, 0.20, 90.0, 270.0, 16));
            s.push((0.49, 0.14));
            Glyph {
                advance: 0.60,
                strokes: vec![s, line(0.12, 0.34, 0.47, 0.34)],
            }
        }
        '\u{2209}' => {
            // NOT AN ELEMENT OF ∉
            let mut s = vec![(0.49, 0.54)];
            extend(&mut s, arc(0.29, 0.34, 0.18, 0.20, 90.0, 270.0, 16));
            s.push((0.49, 0.14));
            Glyph {
                advance: 0.60,
                strokes: vec![
                    s,
                    line(0.12, 0.34, 0.47, 0.34),
                    line(0.17, 0.06, 0.43, 0.62),
                ],
            }
        }
        '\u{2229}' => {
            // INTERSECTION ∩
            let mut s = vec![(0.12, 0.06), (0.12, 0.40)];
            extend(&mut s, arc(0.30, 0.40, 0.18, 0.18, 180.0, 0.0, 16));
            s.push((0.48, 0.06));
            Glyph {
                advance: 0.60,
                strokes: vec![s],
            }
        }
        '\u{222A}' => {
            // UNION ∪
            let mut s = vec![(0.12, 0.58), (0.12, 0.24)];
            extend(&mut s, arc(0.30, 0.24, 0.18, 0.18, 180.0, 360.0, 16));
            s.push((0.48, 0.58));
            Glyph {
                advance: 0.60,
                strokes: vec![s],
            }
        }
        '\u{2205}' => Glyph {
            // EMPTY SET ∅
            advance: 0.60,
            strokes: vec![
                ellipse(0.30, 0.36, 0.18, 0.27, 28),
                line(0.12, 0.04, 0.48, 0.68),
            ],
        },

        // --- Mathematical & logical operators ---
        '\u{2260}' => Glyph {
            // NOT EQUAL TO ≠
            advance: 0.58,
            strokes: vec![
                line(0.10, 0.44, 0.48, 0.44),
                line(0.10, 0.24, 0.48, 0.24),
                line(0.16, 0.08, 0.42, 0.60),
            ],
        },
        '\u{225F}' => {
            // QUESTIONED EQUAL TO ≟ (e.g. P ≟ NP)
            let mut q = arc(0.29, 0.67, 0.085, 0.075, 165.0, -40.0, 12);
            let last = *q.last().unwrap();
            extend(
                &mut q,
                cubic(last, (0.33, 0.58), (0.29, 0.57), (0.29, 0.53), 6),
            );
            Glyph {
                advance: 0.60,
                strokes: vec![
                    q,
                    dot(0.29, 0.43),
                    line(0.10, 0.24, 0.50, 0.24),
                    line(0.10, 0.08, 0.50, 0.08),
                ],
            }
        }
        '\u{2264}' => Glyph {
            // LESS-THAN OR EQUAL TO ≤
            advance: 0.58,
            strokes: vec![
                vec![(0.46, 0.60), (0.12, 0.42), (0.46, 0.24)],
                line(0.12, 0.10, 0.46, 0.10),
            ],
        },
        '\u{2265}' => Glyph {
            // GREATER-THAN OR EQUAL TO ≥
            advance: 0.58,
            strokes: vec![
                vec![(0.12, 0.60), (0.46, 0.42), (0.12, 0.24)],
                line(0.12, 0.10, 0.46, 0.10),
            ],
        },
        '\u{2248}' => {
            // ALMOST EQUAL TO ≈
            let wave = |y0: f64| -> Vec<(f64, f64)> {
                let steps = 16;
                let mut pts = Vec::with_capacity(steps + 1);
                for i in 0..=steps {
                    let t = i as f64 / steps as f64;
                    pts.push((0.09 + 0.40 * t, y0 + 0.055 * (2.0 * PI * t).sin()));
                }
                pts
            };
            Glyph {
                advance: 0.58,
                strokes: vec![wave(0.44), wave(0.24)],
            }
        }
        '\u{2261}' => Glyph {
            // IDENTICAL TO ≡
            advance: 0.58,
            strokes: vec![
                line(0.10, 0.50, 0.48, 0.50),
                line(0.10, 0.34, 0.48, 0.34),
                line(0.10, 0.18, 0.48, 0.18),
            ],
        },
        '\u{00D7}' => Glyph {
            // MULTIPLICATION SIGN ×
            advance: 0.58,
            strokes: vec![line(0.14, 0.19, 0.44, 0.49), line(0.44, 0.19, 0.14, 0.49)],
        },
        '\u{00F7}' => Glyph {
            // DIVISION SIGN ÷
            advance: 0.58,
            strokes: vec![
                line(0.10, 0.34, 0.48, 0.34),
                dot(0.29, 0.52),
                dot(0.29, 0.16),
            ],
        },
        '\u{00B1}' => Glyph {
            // PLUS-MINUS SIGN ±
            advance: 0.58,
            strokes: vec![
                line(0.12, 0.42, 0.46, 0.42),
                line(0.29, 0.25, 0.29, 0.59),
                line(0.12, 0.12, 0.46, 0.12),
            ],
        },
        '\u{221E}' => {
            // INFINITY ∞ (lemniscate)
            let steps = 40;
            let mut pts = Vec::with_capacity(steps + 1);
            for i in 0..=steps {
                let t = (i as f64 / steps as f64) * 2.0 * PI;
                let denom = 1.0 + t.sin().powi(2);
                let x = 0.40 + 0.30 * t.cos() / denom;
                let y = 0.34 + 0.30 * t.sin() * t.cos() / denom;
                pts.push((x, y));
            }
            Glyph {
                advance: 0.80,
                strokes: vec![pts],
            }
        }
        '\u{2200}' => Glyph {
            // FOR ALL ∀
            advance: 0.62,
            strokes: vec![
                vec![(0.08, 0.72), (0.31, 0.0), (0.54, 0.72)],
                line(0.17, 0.46, 0.45, 0.46),
            ],
        },
        '\u{2203}' => Glyph {
            // THERE EXISTS ∃
            advance: 0.56,
            strokes: vec![
                vec![(0.10, 0.72), (0.46, 0.72), (0.46, 0.0), (0.10, 0.0)],
                line(0.14, 0.36, 0.46, 0.36),
            ],
        },
        '\u{00AC}' => Glyph {
            // NOT SIGN ¬
            advance: 0.58,
            strokes: vec![vec![(0.10, 0.42), (0.48, 0.42), (0.48, 0.20)]],
        },
        '\u{2227}' => Glyph {
            // LOGICAL AND ∧
            advance: 0.58,
            strokes: vec![vec![(0.11, 0.12), (0.29, 0.56), (0.47, 0.12)]],
        },
        '\u{2228}' => Glyph {
            // LOGICAL OR ∨
            advance: 0.58,
            strokes: vec![vec![(0.11, 0.56), (0.29, 0.12), (0.47, 0.56)]],
        },
        '\u{2295}' => Glyph {
            // CIRCLED PLUS ⊕
            advance: 0.66,
            strokes: vec![
                ellipse(0.33, 0.34, 0.23, 0.23, 28),
                line(0.10, 0.34, 0.56, 0.34),
                line(0.33, 0.11, 0.33, 0.57),
            ],
        },

        // --- Arrows ---
        '\u{2192}' => Glyph {
            // RIGHTWARDS ARROW →
            advance: 0.76,
            strokes: vec![
                line(0.08, 0.34, 0.68, 0.34),
                vec![(0.50, 0.50), (0.68, 0.34), (0.50, 0.18)],
            ],
        },
        '\u{2190}' => Glyph {
            // LEFTWARDS ARROW ←
            advance: 0.76,
            strokes: vec![
                line(0.08, 0.34, 0.68, 0.34),
                vec![(0.26, 0.50), (0.08, 0.34), (0.26, 0.18)],
            ],
        },
        '\u{2194}' => Glyph {
            // LEFT RIGHT ARROW ↔
            advance: 0.82,
            strokes: vec![
                line(0.08, 0.34, 0.74, 0.34),
                vec![(0.24, 0.49), (0.08, 0.34), (0.24, 0.19)],
                vec![(0.58, 0.49), (0.74, 0.34), (0.58, 0.19)],
            ],
        },
        '\u{2191}' => Glyph {
            // UPWARDS ARROW ↑ (e.g. EQ_REX↑)
            advance: 0.48,
            strokes: vec![
                line(0.24, 0.04, 0.24, 0.68),
                vec![(0.10, 0.52), (0.24, 0.68), (0.38, 0.52)],
            ],
        },
        '\u{2193}' => Glyph {
            // DOWNWARDS ARROW ↓
            advance: 0.48,
            strokes: vec![
                line(0.24, 0.68, 0.24, 0.04),
                vec![(0.10, 0.20), (0.24, 0.04), (0.38, 0.20)],
            ],
        },
        '\u{21D2}' => Glyph {
            // RIGHTWARDS DOUBLE ARROW ⇒
            advance: 0.80,
            strokes: vec![
                line(0.08, 0.42, 0.62, 0.42),
                line(0.08, 0.26, 0.62, 0.26),
                vec![(0.52, 0.54), (0.72, 0.34), (0.52, 0.14)],
            ],
        },
        '\u{21D4}' => Glyph {
            // LEFT RIGHT DOUBLE ARROW ⇔
            advance: 0.86,
            strokes: vec![
                line(0.20, 0.42, 0.66, 0.42),
                line(0.20, 0.26, 0.66, 0.26),
                vec![(0.28, 0.54), (0.08, 0.34), (0.28, 0.14)],
                vec![(0.58, 0.54), (0.78, 0.34), (0.58, 0.14)],
            ],
        },

        // --- Superscripts (0..3, n, k, A, B, P, -, +) ---
        '\u{2070}' => Glyph {
            // SUPERSCRIPT ZERO ⁰
            advance: 0.38,
            strokes: vec![ellipse(0.19, 0.55, 0.11, 0.17, 20)],
        },
        '\u{00B9}' => Glyph {
            // SUPERSCRIPT ONE ¹
            advance: 0.32,
            strokes: vec![
                vec![(0.10, 0.64), (0.17, 0.72), (0.17, 0.38)],
                line(0.09, 0.38, 0.25, 0.38),
            ],
        },
        '\u{00B2}' => {
            // SUPERSCRIPT TWO ²
            let mut s = arc(0.19, 0.63, 0.10, 0.095, 160.0, -32.0, 14);
            s.push((0.08, 0.38));
            s.push((0.30, 0.38));
            Glyph {
                advance: 0.38,
                strokes: vec![s],
            }
        }
        '\u{00B3}' => {
            // SUPERSCRIPT THREE ³
            let mut top = arc(0.18, 0.635, 0.095, 0.085, 155.0, -90.0, 12);
            top.push((0.15, 0.55));
            let mut bot = vec![(0.15, 0.55)];
            extend(&mut bot, arc(0.18, 0.465, 0.105, 0.085, 90.0, -155.0, 12));
            Glyph {
                advance: 0.38,
                strokes: vec![top, bot],
            }
        }
        '\u{207F}' => {
            // SUPERSCRIPT LATIN SMALL LETTER N ⁿ
            let mut arch = vec![(0.08, 0.56)];
            extend(&mut arch, arc(0.19, 0.55, 0.11, 0.09, 180.0, 0.0, 12));
            arch.push((0.30, 0.38));
            Glyph {
                advance: 0.38,
                strokes: vec![line(0.08, 0.64, 0.08, 0.38), arch],
            }
        }
        '\u{1D4F}' => Glyph {
            // MODIFIER LETTER SMALL K ᵏ
            advance: 0.36,
            strokes: vec![
                line(0.08, 0.72, 0.08, 0.38),
                line(0.28, 0.60, 0.08, 0.49),
                line(0.15, 0.53, 0.29, 0.38),
            ],
        },
        '\u{1D2C}' => Glyph {
            // MODIFIER LETTER CAPITAL A ᴬ (e.g. Pᴬ)
            advance: 0.40,
            strokes: vec![
                vec![(0.06, 0.38), (0.20, 0.72), (0.34, 0.38)],
                line(0.11, 0.49, 0.29, 0.49),
            ],
        },
        '\u{1D2E}' => {
            // MODIFIER LETTER CAPITAL B ᴮ (e.g. Pᴮ)
            let mut top = vec![(0.08, 0.72), (0.20, 0.72)];
            extend(&mut top, arc(0.20, 0.64, 0.10, 0.08, 90.0, -90.0, 12));
            top.push((0.08, 0.56));
            let mut bot = vec![(0.08, 0.56), (0.21, 0.56)];
            extend(&mut bot, arc(0.21, 0.47, 0.11, 0.09, 90.0, -90.0, 12));
            bot.push((0.08, 0.38));
            Glyph {
                advance: 0.40,
                strokes: vec![line(0.08, 0.72, 0.08, 0.38), top, bot],
            }
        }
        '\u{1D3E}' => {
            // MODIFIER LETTER CAPITAL P ᴾ (e.g. Σ₂ᴾ)
            let mut bowl = vec![(0.08, 0.72), (0.20, 0.72)];
            extend(&mut bowl, arc(0.20, 0.625, 0.11, 0.095, 90.0, -90.0, 12));
            bowl.push((0.08, 0.53));
            Glyph {
                advance: 0.38,
                strokes: vec![line(0.08, 0.72, 0.08, 0.38), bowl],
            }
        }
        '\u{207B}' => Glyph {
            // SUPERSCRIPT MINUS ⁻
            advance: 0.32,
            strokes: vec![line(0.06, 0.55, 0.26, 0.55)],
        },
        '\u{207A}' => Glyph {
            // SUPERSCRIPT PLUS ⁺
            advance: 0.36,
            strokes: vec![line(0.07, 0.55, 0.29, 0.55), line(0.18, 0.44, 0.18, 0.66)],
        },

        // --- Subscripts (0..2, p, L, k) ---
        '\u{2080}' => Glyph {
            // SUBSCRIPT ZERO ₀
            advance: 0.38,
            strokes: vec![ellipse(0.19, 0.06, 0.11, 0.17, 20)],
        },
        '\u{2081}' => Glyph {
            // SUBSCRIPT ONE ₁
            advance: 0.32,
            strokes: vec![
                vec![(0.10, 0.15), (0.17, 0.23), (0.17, -0.11)],
                line(0.09, -0.11, 0.25, -0.11),
            ],
        },
        '\u{2082}' => {
            // SUBSCRIPT TWO ₂
            let mut s = arc(0.19, 0.14, 0.10, 0.095, 160.0, -32.0, 14);
            s.push((0.08, -0.11));
            s.push((0.30, -0.11));
            Glyph {
                advance: 0.38,
                strokes: vec![s],
            }
        }
        '\u{209A}' => Glyph {
            // LATIN SUBSCRIPT SMALL LETTER P ₚ (e.g. ≤ₚ)
            advance: 0.36,
            strokes: vec![
                line(0.08, 0.18, 0.08, -0.14),
                ellipse(0.19, 0.07, 0.11, 0.11, 18),
            ],
        },
        '\u{2097}' => Glyph {
            // LATIN SUBSCRIPT SMALL LETTER L ₗ (e.g. ≤ₗ)
            advance: 0.24,
            strokes: vec![line(0.12, 0.24, 0.12, -0.10)],
        },
        '\u{2096}' => Glyph {
            // LATIN SUBSCRIPT SMALL LETTER K ₖ
            advance: 0.36,
            strokes: vec![
                line(0.08, 0.24, 0.08, -0.10),
                line(0.28, 0.12, 0.08, 0.01),
                line(0.15, 0.05, 0.29, -0.10),
            ],
        },

        // --- Greek letters commonly used in CS & complexity theory ---
        '\u{03A3}' => Glyph {
            // GREEK CAPITAL LETTER SIGMA Σ
            advance: 0.60,
            strokes: vec![vec![
                (0.51, 0.72),
                (0.09, 0.72),
                (0.36, 0.36),
                (0.09, 0.0),
                (0.51, 0.0),
            ]],
        },
        '\u{03A0}' => Glyph {
            // GREEK CAPITAL LETTER PI Π
            advance: 0.64,
            strokes: vec![vec![(0.11, 0.0), (0.11, 0.72), (0.53, 0.72), (0.53, 0.0)]],
        },
        '\u{0394}' => Glyph {
            // GREEK CAPITAL LETTER DELTA Δ
            advance: 0.64,
            strokes: vec![vec![(0.08, 0.0), (0.32, 0.72), (0.56, 0.0), (0.08, 0.0)]],
        },
        '\u{03A9}' => {
            // GREEK CAPITAL LETTER OMEGA Ω
            let mut s = vec![(0.07, 0.0), (0.22, 0.0)];
            extend(&mut s, arc(0.33, 0.38, 0.23, 0.34, 240.0, -60.0, 28));
            s.push((0.44, 0.0));
            s.push((0.59, 0.0));
            Glyph {
                advance: 0.66,
                strokes: vec![s],
            }
        }
        '\u{0398}' => Glyph {
            // GREEK CAPITAL LETTER THETA Θ
            advance: 0.68,
            strokes: vec![
                ellipse(0.34, 0.36, 0.25, 0.36, 32),
                line(0.16, 0.36, 0.52, 0.36),
            ],
        },
        '\u{039B}' => Glyph {
            // GREEK CAPITAL LETTER LAMBDA Λ
            advance: 0.62,
            strokes: vec![vec![(0.08, 0.0), (0.31, 0.72), (0.54, 0.0)]],
        },
        '\u{03B5}' => {
            // GREEK SMALL LETTER EPSILON ε
            let mut top = arc(0.28, 0.39, 0.16, 0.13, 25.0, 270.0, 14);
            top.push((0.36, 0.26));
            let mut bot = vec![(0.36, 0.26)];
            extend(&mut bot, arc(0.28, 0.13, 0.17, 0.13, 90.0, 335.0, 14));
            Glyph {
                advance: 0.50,
                strokes: vec![top, bot],
            }
        }
        '\u{03BB}' => Glyph {
            // GREEK SMALL LETTER LAMBDA λ
            advance: 0.52,
            strokes: vec![vec![(0.11, 0.72), (0.43, 0.0)], line(0.26, 0.38, 0.08, 0.0)],
        },
        '\u{03C0}' => Glyph {
            // GREEK SMALL LETTER PI π
            advance: 0.58,
            strokes: vec![
                line(0.07, 0.52, 0.51, 0.52),
                line(0.18, 0.52, 0.15, 0.0),
                line(0.40, 0.52, 0.42, 0.0),
            ],
        },
        '\u{03C6}' => Glyph {
            // GREEK SMALL LETTER PHI φ
            advance: 0.58,
            strokes: vec![
                ellipse(0.29, 0.26, 0.19, 0.25, 24),
                line(0.29, 0.62, 0.29, -0.14),
            ],
        },

        '\u{221A}' => Glyph {
            // SQUARE ROOT √
            advance: 0.60,
            strokes: vec![vec![
                (0.06, 0.34),
                (0.14, 0.38),
                (0.26, 0.0),
                (0.50, 0.72),
                (0.57, 0.72),
            ]],
        },

        // --- Fallback missing-glyph (.notdef) box ---
        _ => Glyph {
            advance: 0.60,
            strokes: vec![vec![
                (0.10, 0.0),
                (0.50, 0.0),
                (0.50, 0.72),
                (0.10, 0.72),
                (0.10, 0.0),
            ]],
        },
    }
}

/// Computer Modern / academic book serif variant of `glyph_for_char`.
///
/// Augments Latin uppercase, lowercase, and selected Greek/macron letters with
/// crisp horizontal cap/foot serifs and vertical arm tips while widening
/// advance widths symmetrically so serifs stay strictly inside the em cell.
fn serif_glyph_for_char(ch: char) -> Glyph {
    let mut g = glyph_for_char(ch);
    let shift_x = |g: &mut Glyph, dx: f64, extra_adv: f64| {
        for s in &mut g.strokes {
            for p in s.iter_mut() {
                p.0 += dx;
            }
        }
        g.advance += extra_adv;
    };

    match ch {
        // Uppercase A..=Z + Ā
        'A' => {
            shift_x(&mut g, 0.03, 0.06);
            g.strokes.push(line(0.05, 0.0, 0.19, 0.0));
            g.strokes.push(line(0.49, 0.0, 0.63, 0.0));
        }
        '\u{0100}' => {
            shift_x(&mut g, 0.03, 0.06);
            g.strokes.push(line(0.05, 0.0, 0.19, 0.0));
            g.strokes.push(line(0.49, 0.0, 0.63, 0.0));
        }
        'B' | 'D' => {
            shift_x(&mut g, 0.03, 0.05);
            g.strokes.push(line(0.06, 0.72, 0.18, 0.72));
            g.strokes.push(line(0.06, 0.0, 0.18, 0.0));
        }
        'C' => {
            shift_x(&mut g, 0.01, 0.02);
            g.strokes.push(line(0.54, 0.70, 0.54, 0.54));
        }
        'E' => {
            shift_x(&mut g, 0.03, 0.06);
            g.strokes.push(line(0.06, 0.72, 0.18, 0.72));
            g.strokes.push(line(0.06, 0.0, 0.18, 0.0));
            g.strokes.push(line(0.50, 0.72, 0.50, 0.63));
            g.strokes.push(line(0.51, 0.0, 0.51, 0.09));
            g.strokes.push(line(0.45, 0.42, 0.45, 0.32));
        }
        'F' => {
            shift_x(&mut g, 0.03, 0.06);
            g.strokes.push(line(0.06, 0.72, 0.18, 0.72));
            g.strokes.push(line(0.06, 0.0, 0.21, 0.0));
            g.strokes.push(line(0.49, 0.72, 0.49, 0.63));
            g.strokes.push(line(0.44, 0.42, 0.44, 0.32));
        }
        'G' => {
            shift_x(&mut g, 0.01, 0.03);
            g.strokes.push(line(0.54, 0.70, 0.54, 0.54));
            g.strokes.push(line(0.54, 0.35, 0.64, 0.35));
        }
        'H' => {
            shift_x(&mut g, 0.03, 0.06);
            g.strokes.push(line(0.06, 0.72, 0.20, 0.72));
            g.strokes.push(line(0.06, 0.0, 0.20, 0.0));
            g.strokes.push(line(0.50, 0.72, 0.64, 0.72));
            g.strokes.push(line(0.50, 0.0, 0.64, 0.0));
        }
        'I' => {
            shift_x(&mut g, 0.02, 0.04);
            g.strokes.push(line(0.08, 0.72, 0.32, 0.72));
            g.strokes.push(line(0.08, 0.0, 0.32, 0.0));
        }
        'J' => {
            shift_x(&mut g, 0.02, 0.05);
            g.strokes.push(line(0.32, 0.72, 0.48, 0.72));
        }
        'K' => {
            shift_x(&mut g, 0.03, 0.06);
            g.strokes.push(line(0.06, 0.72, 0.20, 0.72));
            g.strokes.push(line(0.06, 0.0, 0.20, 0.0));
            g.strokes.push(line(0.47, 0.72, 0.61, 0.72));
            g.strokes.push(line(0.48, 0.0, 0.62, 0.0));
        }
        'L' => {
            shift_x(&mut g, 0.03, 0.06);
            g.strokes.push(line(0.06, 0.72, 0.20, 0.72));
            g.strokes.push(line(0.06, 0.0, 0.18, 0.0));
            g.strokes.push(line(0.48, 0.0, 0.48, 0.10));
        }
        'M' => {
            shift_x(&mut g, 0.03, 0.06);
            g.strokes.push(line(0.06, 0.72, 0.18, 0.72));
            g.strokes.push(line(0.06, 0.0, 0.20, 0.0));
            g.strokes.push(line(0.66, 0.72, 0.78, 0.72));
            g.strokes.push(line(0.64, 0.0, 0.78, 0.0));
        }
        'N' => {
            shift_x(&mut g, 0.03, 0.06);
            g.strokes.push(line(0.06, 0.72, 0.18, 0.72));
            g.strokes.push(line(0.06, 0.0, 0.20, 0.0));
            g.strokes.push(line(0.50, 0.72, 0.64, 0.72));
        }
        'P' => {
            shift_x(&mut g, 0.03, 0.05);
            g.strokes.push(line(0.06, 0.72, 0.18, 0.72));
            g.strokes.push(line(0.06, 0.0, 0.21, 0.0));
        }
        'R' => {
            shift_x(&mut g, 0.03, 0.06);
            g.strokes.push(line(0.06, 0.72, 0.18, 0.72));
            g.strokes.push(line(0.06, 0.0, 0.20, 0.0));
            g.strokes.push(line(0.49, 0.0, 0.62, 0.0));
        }
        'T' => {
            shift_x(&mut g, 0.02, 0.04);
            g.strokes.push(line(0.08, 0.72, 0.08, 0.62));
            g.strokes.push(line(0.52, 0.72, 0.52, 0.62));
            g.strokes.push(line(0.21, 0.0, 0.39, 0.0));
        }
        'U' => {
            shift_x(&mut g, 0.03, 0.06);
            g.strokes.push(line(0.06, 0.72, 0.20, 0.72));
            g.strokes.push(line(0.50, 0.72, 0.64, 0.72));
        }
        'V' => {
            shift_x(&mut g, 0.03, 0.06);
            g.strokes.push(line(0.04, 0.72, 0.18, 0.72));
            g.strokes.push(line(0.48, 0.72, 0.62, 0.72));
        }
        'W' => {
            shift_x(&mut g, 0.03, 0.06);
            g.strokes.push(line(0.04, 0.72, 0.17, 0.72));
            g.strokes.push(line(0.71, 0.72, 0.84, 0.72));
        }
        'X' => {
            shift_x(&mut g, 0.03, 0.06);
            g.strokes.push(line(0.05, 0.72, 0.19, 0.72));
            g.strokes.push(line(0.47, 0.72, 0.61, 0.72));
            g.strokes.push(line(0.05, 0.0, 0.19, 0.0));
            g.strokes.push(line(0.47, 0.0, 0.61, 0.0));
        }
        'Y' => {
            shift_x(&mut g, 0.03, 0.06);
            g.strokes.push(line(0.05, 0.72, 0.19, 0.72));
            g.strokes.push(line(0.45, 0.72, 0.59, 0.72));
            g.strokes.push(line(0.24, 0.0, 0.40, 0.0));
        }
        'Z' => {
            shift_x(&mut g, 0.02, 0.04);
            g.strokes.push(line(0.10, 0.72, 0.10, 0.63));
            g.strokes.push(line(0.50, 0.0, 0.50, 0.09));
        }

        // Lowercase book serifs (a..=z)
        'a' => {
            shift_x(&mut g, 0.01, 0.04);
            g.strokes.push(line(0.42, 0.0, 0.52, 0.0));
        }
        'b' => {
            shift_x(&mut g, 0.02, 0.03);
            g.strokes.push(line(0.06, 0.74, 0.13, 0.74));
            g.strokes.push(line(0.07, 0.0, 0.14, 0.0));
        }
        'd' => {
            shift_x(&mut g, 0.01, 0.04);
            g.strokes.push(line(0.41, 0.74, 0.48, 0.74));
            g.strokes.push(line(0.44, 0.0, 0.53, 0.0));
        }
        'f' => {
            shift_x(&mut g, 0.02, 0.04);
            g.strokes.push(line(0.11, 0.0, 0.27, 0.0));
        }
        'h' => {
            shift_x(&mut g, 0.02, 0.05);
            g.strokes.push(line(0.06, 0.74, 0.13, 0.74));
            g.strokes.push(line(0.06, 0.0, 0.18, 0.0));
            g.strokes.push(line(0.40, 0.0, 0.52, 0.0));
        }
        'i' => {
            shift_x(&mut g, 0.03, 0.06);
            g.strokes.push(line(0.08, 0.52, 0.16, 0.52));
            g.strokes.push(line(0.07, 0.0, 0.23, 0.0));
        }
        'j' => {
            shift_x(&mut g, 0.02, 0.04);
            g.strokes.push(line(0.12, 0.52, 0.21, 0.52));
        }
        'k' => {
            shift_x(&mut g, 0.02, 0.05);
            g.strokes.push(line(0.06, 0.74, 0.13, 0.74));
            g.strokes.push(line(0.06, 0.0, 0.18, 0.0));
            g.strokes.push(line(0.41, 0.0, 0.53, 0.0));
        }
        'l' => {
            shift_x(&mut g, 0.03, 0.06);
            g.strokes.push(line(0.08, 0.74, 0.16, 0.74));
            g.strokes.push(line(0.07, 0.0, 0.23, 0.0));
        }
        'm' => {
            shift_x(&mut g, 0.02, 0.05);
            g.strokes.push(line(0.06, 0.52, 0.13, 0.52));
            g.strokes.push(line(0.06, 0.0, 0.18, 0.0));
            g.strokes.push(line(0.36, 0.0, 0.48, 0.0));
            g.strokes.push(line(0.64, 0.0, 0.76, 0.0));
        }
        'n' => {
            shift_x(&mut g, 0.02, 0.05);
            g.strokes.push(line(0.06, 0.52, 0.13, 0.52));
            g.strokes.push(line(0.06, 0.0, 0.18, 0.0));
            g.strokes.push(line(0.40, 0.0, 0.52, 0.0));
        }
        'p' => {
            shift_x(&mut g, 0.02, 0.04);
            g.strokes.push(line(0.06, 0.52, 0.13, 0.52));
            g.strokes.push(line(0.06, -0.15, 0.18, -0.15));
        }
        'q' => {
            shift_x(&mut g, 0.01, 0.04);
            g.strokes.push(line(0.41, -0.15, 0.53, -0.15));
        }
        'r' => {
            shift_x(&mut g, 0.02, 0.04);
            g.strokes.push(line(0.06, 0.52, 0.13, 0.52));
            g.strokes.push(line(0.06, 0.0, 0.19, 0.0));
        }
        'u' => {
            shift_x(&mut g, 0.02, 0.05);
            g.strokes.push(line(0.06, 0.52, 0.13, 0.52));
            g.strokes.push(line(0.40, 0.52, 0.47, 0.52));
            g.strokes.push(line(0.43, 0.0, 0.52, 0.0));
        }
        'v' => {
            shift_x(&mut g, 0.02, 0.05);
            g.strokes.push(line(0.04, 0.52, 0.15, 0.52));
            g.strokes.push(line(0.39, 0.52, 0.50, 0.52));
        }
        'w' => {
            shift_x(&mut g, 0.02, 0.05);
            g.strokes.push(line(0.04, 0.52, 0.14, 0.52));
            g.strokes.push(line(0.64, 0.52, 0.74, 0.52));
        }
        'x' => {
            shift_x(&mut g, 0.02, 0.05);
            g.strokes.push(line(0.05, 0.52, 0.16, 0.52));
            g.strokes.push(line(0.38, 0.52, 0.49, 0.52));
            g.strokes.push(line(0.05, 0.0, 0.16, 0.0));
            g.strokes.push(line(0.38, 0.0, 0.49, 0.0));
        }
        'y' => {
            shift_x(&mut g, 0.02, 0.05);
            g.strokes.push(line(0.04, 0.52, 0.15, 0.52));
            g.strokes.push(line(0.39, 0.52, 0.50, 0.52));
        }
        _ => {}
    }

    g
}

#[inline]
fn line(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<(f64, f64)> {
    vec![(x0, y0), (x1, y1)]
}

#[inline]
fn dot(x: f64, y: f64) -> Vec<(f64, f64)> {
    vec![(x, y - 0.008), (x, y + 0.008)]
}

fn arc(
    cx: f64,
    cy: f64,
    rx: f64,
    ry: f64,
    start_deg: f64,
    end_deg: f64,
    steps: usize,
) -> Vec<(f64, f64)> {
    let steps = steps.max(1);
    let start_rad = start_deg.to_radians();
    let end_rad = end_deg.to_radians();
    let mut pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let t = i as f64 / steps as f64;
        let a = start_rad + (end_rad - start_rad) * t;
        pts.push((cx + rx * a.cos(), cy + ry * a.sin()));
    }
    pts
}

fn ellipse(cx: f64, cy: f64, rx: f64, ry: f64, steps: usize) -> Vec<(f64, f64)> {
    let steps = steps.max(4);
    let mut pts = Vec::with_capacity(steps + 1);
    for i in 0..steps {
        let a = (i as f64 / steps as f64) * 2.0 * PI;
        pts.push((cx + rx * a.cos(), cy + ry * a.sin()));
    }
    pts.push(pts[0]);
    pts
}

fn cubic(
    p0: (f64, f64),
    p1: (f64, f64),
    p2: (f64, f64),
    p3: (f64, f64),
    steps: usize,
) -> Vec<(f64, f64)> {
    let steps = steps.max(1);
    let mut pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let t = i as f64 / steps as f64;
        let u = 1.0 - t;
        let u2 = u * u;
        let t2 = t * t;
        let x = u2 * u * p0.0 + 3.0 * u2 * t * p1.0 + 3.0 * u * t2 * p2.0 + t2 * t * p3.0;
        let y = u2 * u * p0.1 + 3.0 * u2 * t * p1.1 + 3.0 * u * t2 * p2.1 + t2 * t * p3.1;
        pts.push((x, y));
    }
    pts
}

fn extend(dst: &mut Vec<(f64, f64)>, src: Vec<(f64, f64)>) {
    let mut iter = src.into_iter();
    if let (Some(&(lx, ly)), Some(first)) = (dst.last(), iter.next()) {
        let dx = first.0 - lx;
        let dy = first.1 - ly;
        if dx * dx + dy * dy > 1e-12 {
            dst.push(first);
        }
    }
    dst.extend(iter);
}
