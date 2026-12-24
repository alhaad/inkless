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

/// Returns the advance width (in em units) for any Unicode scalar value.
pub(crate) fn glyph_advance(ch: char) -> f64 {
    match ch {
        '\t' => SPACE_ADVANCE * 4.0,
        c if (c as u32) < 32 => 0.0,
        _ => glyph_for_char(ch).advance,
    }
}

/// Looks up the vector glyph for a character.
///
/// Printable ASCII `32..=126` each have a bespoke geometric sans-serif glyph.
/// Control characters return empty zero-width glyphs (except `\t` which advances
/// 4 spaces). Non-ASCII characters fall back to the `.notdef` box glyph.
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
