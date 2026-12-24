//! sRGB color representation, CSS/SVG color parsing, Porter-Duff blending, and WCAG 2.1 contrast.

/// An 8-bit per channel sRGB color with alpha (`0` = transparent, `255` = opaque).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const BLACK: Color = Color::rgb(0, 0, 0);
    pub const WHITE: Color = Color::rgb(255, 255, 255);
    pub const TRANSPARENT: Color = Color::rgba(0, 0, 0, 0);
    pub const RED: Color = Color::rgb(255, 0, 0);
    pub const GREEN: Color = Color::rgb(0, 128, 0);
    pub const BLUE: Color = Color::rgb(0, 0, 255);

    /// Creates an opaque sRGB color (`a = 255`).
    #[inline]
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    /// Creates an sRGB color with explicit alpha.
    #[inline]
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    /// Creates an opaque color from a packed `0xRRGGBB` integer.
    #[inline]
    pub const fn from_hex_u32(hex: u32) -> Self {
        Self {
            r: ((hex >> 16) & 0xFF) as u8,
            g: ((hex >> 8) & 0xFF) as u8,
            b: (hex & 0xFF) as u8,
            a: 255,
        }
    }

    /// Scales this color's alpha by `opacity` (clamped to `[0.0, 1.0]`).
    #[inline]
    pub fn with_opacity(self, opacity: f64) -> Self {
        let factor = if opacity.is_finite() {
            opacity.clamp(0.0, 1.0)
        } else {
            1.0
        };
        let a = ((self.a as f64) * factor).round().clamp(0.0, 255.0) as u8;
        Self { a, ..self }
    }

    /// Parses a CSS/SVG color string.
    ///
    /// Supports:
    /// - `#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`
    /// - `rgb(r, g, b)`, `rgba(r, g, b, a)` (integers, floats, percentages, comma or space syntax)
    /// - `hsl(h, s%, l%)`, `hsla(h, s%, l%, a)`
    /// - `transparent`
    /// - All 148 standard W3C SVG/CSS named colors
    ///
    /// Returns `None` for `"none"`, `"currentColor"`, or unrecognized values.
    pub fn parse(s: &str) -> Option<Color> {
        let trimmed = s.trim();
        if trimmed.is_empty() {
            return None;
        }
        if let Some(hex) = trimmed.strip_prefix('#') {
            return parse_hex_color(hex);
        }

        let lower = trimmed.to_ascii_lowercase();
        if lower == "none" || lower == "currentcolor" {
            return None;
        }
        if lower == "transparent" {
            return Some(Color::TRANSPARENT);
        }

        if let Some(inner) = strip_func(&lower, "rgb") {
            return parse_rgb_func(inner);
        }
        if let Some(inner) = strip_func(&lower, "rgba") {
            return parse_rgb_func(inner);
        }
        if let Some(inner) = strip_func(&lower, "hsl") {
            return parse_hsl_func(inner);
        }
        if let Some(inner) = strip_func(&lower, "hsla") {
            return parse_hsl_func(inner);
        }

        lookup_named_color(&lower)
    }

    /// Formats the color as lowercase `#rrggbb` (when `a == 255`) or `#rrggbbaa` (when `a < 255`).
    pub fn to_hex(&self) -> String {
        if self.a == 255 {
            format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
        } else {
            format!("#{:02x}{:02x}{:02x}{:02x}", self.r, self.g, self.b, self.a)
        }
    }

    /// Computes the exact WCAG 2.1 relative luminance in `[0.0, 1.0]` using sRGB linearization.
    pub fn relative_luminance(&self) -> f64 {
        let r = srgb_to_linear(self.r);
        let g = srgb_to_linear(self.g);
        let b = srgb_to_linear(self.b);
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    /// Computes the exact WCAG 2.1 contrast ratio `(L1 + 0.05) / (L2 + 0.05)` in `[1.0, 21.0]`.
    pub fn contrast_ratio(a: Color, b: Color) -> f64 {
        let la = a.relative_luminance();
        let lb = b.relative_luminance();
        let (lighter, darker) = if la >= lb { (la, lb) } else { (lb, la) };
        (lighter + 0.05) / (darker + 0.05)
    }

    /// Composites `fg` over `bg` using Porter-Duff source-over alpha blending.
    pub fn blend_over(fg: Color, bg: Color) -> Color {
        let fa = (fg.a as f64) / 255.0;
        let ba = (bg.a as f64) / 255.0;
        let out_a = fa + ba * (1.0 - fa);
        if out_a <= 1e-12 {
            return Color::TRANSPARENT;
        }
        let blend_ch = |fc: u8, bc: u8| -> u8 {
            let v = ((fc as f64) * fa + (bc as f64) * ba * (1.0 - fa)) / out_a;
            v.round().clamp(0.0, 255.0) as u8
        };
        Color {
            r: blend_ch(fg.r, bg.r),
            g: blend_ch(fg.g, bg.g),
            b: blend_ch(fg.b, bg.b),
            a: (out_a * 255.0).round().clamp(0.0, 255.0) as u8,
        }
    }
}

#[inline]
fn srgb_to_linear(channel: u8) -> f64 {
    let c = (channel as f64) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn strip_func<'a>(s: &'a str, name: &str) -> Option<&'a str> {
    let rest = s.strip_prefix(name)?;
    let rest = rest.trim_start();
    let rest = rest.strip_prefix('(')?;
    rest.strip_suffix(')')
}

fn parse_hex_color(hex: &str) -> Option<Color> {
    let bytes = hex.as_bytes();
    let nibble = |b: u8| -> Option<u8> {
        match b {
            b'0'..=b'9' => Some(b - b'0'),
            b'a'..=b'f' => Some(b - b'a' + 10),
            b'A'..=b'F' => Some(b - b'A' + 10),
            _ => None,
        }
    };
    let pair = |hi: u8, lo: u8| -> Option<u8> { Some((nibble(hi)? << 4) | nibble(lo)?) };
    let dup = |b: u8| -> Option<u8> {
        let v = nibble(b)?;
        Some((v << 4) | v)
    };

    match bytes.len() {
        3 => Some(Color::rgb(dup(bytes[0])?, dup(bytes[1])?, dup(bytes[2])?)),
        4 => Some(Color::rgba(
            dup(bytes[0])?,
            dup(bytes[1])?,
            dup(bytes[2])?,
            dup(bytes[3])?,
        )),
        6 => Some(Color::rgb(
            pair(bytes[0], bytes[1])?,
            pair(bytes[2], bytes[3])?,
            pair(bytes[4], bytes[5])?,
        )),
        8 => Some(Color::rgba(
            pair(bytes[0], bytes[1])?,
            pair(bytes[2], bytes[3])?,
            pair(bytes[4], bytes[5])?,
            pair(bytes[6], bytes[7])?,
        )),
        _ => None,
    }
}

/// Splits CSS functional color arguments supporting both comma-separated (`a, b, c[, d]`)
/// and CSS Color 4 space-separated (`a b c [/ d]`) syntaxes.
fn split_color_args(inner: &str) -> Option<(Vec<&str>, Option<&str>)> {
    let trimmed = inner.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.contains(',') {
        let parts: Vec<&str> = trimmed.split(',').map(str::trim).collect();
        match parts.len() {
            3 => Some((parts, None)),
            4 => Some((parts[..3].to_vec(), Some(parts[3]))),
            _ => None,
        }
    } else if let Some((lhs, rhs)) = trimmed.split_once('/') {
        let parts: Vec<&str> = lhs.split_whitespace().collect();
        if parts.len() != 3 {
            return None;
        }
        let alpha = rhs.trim();
        if alpha.is_empty() {
            return None;
        }
        Some((parts, Some(alpha)))
    } else {
        let parts: Vec<&str> = trimmed.split_whitespace().collect();
        match parts.len() {
            3 => Some((parts, None)),
            4 => Some((parts[..3].to_vec(), Some(parts[3]))),
            _ => None,
        }
    }
}

fn parse_rgb_channel(tok: &str) -> Option<u8> {
    let tok = tok.trim();
    if let Some(pct_str) = tok.strip_suffix('%') {
        let pct = pct_str.trim().parse::<f64>().ok()?;
        if !pct.is_finite() {
            return None;
        }
        Some(((pct / 100.0) * 255.0).round().clamp(0.0, 255.0) as u8)
    } else {
        let val = tok.parse::<f64>().ok()?;
        if !val.is_finite() {
            return None;
        }
        Some(val.round().clamp(0.0, 255.0) as u8)
    }
}

fn parse_alpha_channel(tok: &str) -> Option<u8> {
    let tok = tok.trim();
    let ratio = if let Some(pct_str) = tok.strip_suffix('%') {
        let pct = pct_str.trim().parse::<f64>().ok()?;
        if !pct.is_finite() {
            return None;
        }
        pct / 100.0
    } else {
        let val = tok.parse::<f64>().ok()?;
        if !val.is_finite() {
            return None;
        }
        val
    };
    Some((ratio.clamp(0.0, 1.0) * 255.0).round() as u8)
}

fn parse_rgb_func(inner: &str) -> Option<Color> {
    let (channels, alpha_tok) = split_color_args(inner)?;
    let r = parse_rgb_channel(channels[0])?;
    let g = parse_rgb_channel(channels[1])?;
    let b = parse_rgb_channel(channels[2])?;
    let a = match alpha_tok {
        Some(tok) => parse_alpha_channel(tok)?,
        None => 255,
    };
    Some(Color::rgba(r, g, b, a))
}

fn parse_hue_degrees(tok: &str) -> Option<f64> {
    let tok = tok.trim();
    let deg = if let Some(v) = tok.strip_suffix("deg") {
        v.trim().parse::<f64>().ok()?
    } else if let Some(v) = tok.strip_suffix("grad") {
        v.trim().parse::<f64>().ok()? * 0.9
    } else if let Some(v) = tok.strip_suffix("rad") {
        v.trim().parse::<f64>().ok()?.to_degrees()
    } else if let Some(v) = tok.strip_suffix("turn") {
        v.trim().parse::<f64>().ok()? * 360.0
    } else {
        tok.parse::<f64>().ok()?
    };
    if !deg.is_finite() {
        return None;
    }
    Some(deg.rem_euclid(360.0))
}

fn parse_percent_0_1(tok: &str) -> Option<f64> {
    let tok = tok.trim();
    let num_str = tok.strip_suffix('%').unwrap_or(tok).trim();
    let val = num_str.parse::<f64>().ok()?;
    if !val.is_finite() {
        return None;
    }
    Some((val / 100.0).clamp(0.0, 1.0))
}

fn parse_hsl_func(inner: &str) -> Option<Color> {
    let (channels, alpha_tok) = split_color_args(inner)?;
    let h = parse_hue_degrees(channels[0])?;
    let s = parse_percent_0_1(channels[1])?;
    let l = parse_percent_0_1(channels[2])?;
    let a = match alpha_tok {
        Some(tok) => parse_alpha_channel(tok)?,
        None => 255,
    };

    let (r, g, b) = hsl_to_rgb(h, s, l);
    Some(Color::rgba(r, g, b, a))
}

fn hsl_to_rgb(h_deg: f64, s: f64, l: f64) -> (u8, u8, u8) {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let h_sector = h_deg / 60.0;
    let x = c * (1.0 - (h_sector % 2.0 - 1.0).abs());
    let (r1, g1, b1) = if h_sector < 1.0 {
        (c, x, 0.0)
    } else if h_sector < 2.0 {
        (x, c, 0.0)
    } else if h_sector < 3.0 {
        (0.0, c, x)
    } else if h_sector < 4.0 {
        (0.0, x, c)
    } else if h_sector < 5.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    let m = l - c * 0.5;
    let to_u8 = |v: f64| ((v + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    (to_u8(r1), to_u8(g1), to_u8(b1))
}

/// Resolves all 148 standard W3C CSS Color 4 / SVG named colors (lowercase input).
fn lookup_named_color(name: &str) -> Option<Color> {
    let hex: u32 = match name {
        // Neutrals & whites
        "black" => 0x000000,
        "white" => 0xFFFFFF,
        "dimgray" | "dimgrey" => 0x696969,
        "gray" | "grey" => 0x808080,
        "darkgray" | "darkgrey" => 0xA9A9A9,
        "silver" => 0xC0C0C0,
        "lightgray" | "lightgrey" => 0xD3D3D3,
        "gainsboro" => 0xDCDCDC,
        "whitesmoke" => 0xF5F5F5,
        "ghostwhite" => 0xF8F8FF,
        "snow" => 0xFFFAFA,
        "ivory" => 0xFFFFF0,
        "floralwhite" => 0xFFFAF0,
        "linen" => 0xFAF0E6,
        "seashell" => 0xFFF5EE,
        "oldlace" => 0xFDF5E6,
        "antiquewhite" => 0xFAEBD7,
        "beige" => 0xF5F5DC,
        "cornsilk" => 0xFFF8DC,
        "mintcream" => 0xF5FFFA,
        "honeydew" => 0xF0FFF0,
        "azure" => 0xF0FFFF,
        "aliceblue" => 0xF0F8FF,
        "lavenderblush" => 0xFFF0F5,
        "mistyrose" => 0xFFE4E1,

        // Slate & cool grays
        "darkslategray" | "darkslategrey" => 0x2F4F4F,
        "slategray" | "slategrey" => 0x708090,
        "lightslategray" | "lightslategrey" => 0x778899,
        "lightsteelblue" => 0xB0C4DE,
        "steelblue" => 0x4682B4,

        // Reds & pinks
        "red" => 0xFF0000,
        "darkred" => 0x8B0000,
        "maroon" => 0x800000,
        "firebrick" => 0xB22222,
        "crimson" => 0xDC143C,
        "indianred" => 0xCD5C5C,
        "brown" => 0xA52A2A,
        "salmon" => 0xFA8072,
        "darksalmon" => 0xE9967A,
        "lightsalmon" => 0xFFA07A,
        "lightcoral" => 0xF08080,
        "coral" => 0xFF7F50,
        "tomato" => 0xFF6347,
        "orangered" => 0xFF4500,
        "pink" => 0xFFC0CB,
        "lightpink" => 0xFFB6C1,
        "hotpink" => 0xFF69B4,
        "deeppink" => 0xFF1493,
        "palevioletred" => 0xDB7093,
        "mediumvioletred" => 0xC71585,

        // Oranges, yellows & browns
        "orange" => 0xFFA500,
        "darkorange" => 0xFF8C00,
        "gold" => 0xFFD700,
        "yellow" => 0xFFFF00,
        "lightyellow" => 0xFFFFE0,
        "lemonchiffon" => 0xFFFACD,
        "lightgoldenrodyellow" => 0xFAFAD2,
        "papayawhip" => 0xFFEFD5,
        "moccasin" => 0xFFE4B5,
        "peachpuff" => 0xFFDAB9,
        "bisque" => 0xFFE4C4,
        "blanchedalmond" => 0xFFEBCD,
        "navajowhite" => 0xFFDEAD,
        "wheat" => 0xF5DEB3,
        "palegoldenrod" => 0xEEE8AA,
        "khaki" => 0xF0E68C,
        "darkkhaki" => 0xBDB76B,
        "goldenrod" => 0xDAA520,
        "darkgoldenrod" => 0xB8860B,
        "burlywood" => 0xDEB887,
        "tan" => 0xD2B48C,
        "rosybrown" => 0xBC8F8F,
        "sandybrown" => 0xF4A460,
        "peru" => 0xCD853F,
        "chocolate" => 0xD2691E,
        "saddlebrown" => 0x8B4513,
        "sienna" => 0xA0522D,

        // Greens & teals
        "green" => 0x008000,
        "darkgreen" => 0x006400,
        "forestgreen" => 0x228B22,
        "seagreen" => 0x2E8B57,
        "mediumseagreen" => 0x3CB371,
        "darkseagreen" => 0x8FBC8F,
        "lightseagreen" => 0x20B2AA,
        "limegreen" => 0x32CD32,
        "lime" => 0x00FF00,
        "chartreuse" => 0x7FFF00,
        "lawngreen" => 0x7CFC00,
        "greenyellow" => 0xADFF2F,
        "yellowgreen" => 0x9ACD32,
        "olivedrab" => 0x6B8E23,
        "olive" => 0x808000,
        "darkolivegreen" => 0x556B2F,
        "lightgreen" => 0x90EE90,
        "palegreen" => 0x98FB98,
        "springgreen" => 0x00FF7F,
        "mediumspringgreen" => 0x00FA9A,
        "mediumaquamarine" => 0x66CDAA,
        "aquamarine" => 0x7FFFD4,
        "teal" => 0x008080,
        "darkcyan" => 0x008B8B,

        // Cyans & blues
        "aqua" | "cyan" => 0x00FFFF,
        "lightcyan" => 0xE0FFFF,
        "paleturquoise" => 0xAFEEEE,
        "turquoise" => 0x40E0D0,
        "mediumturquoise" => 0x48D1CC,
        "darkturquoise" => 0x00CED1,
        "cadetblue" => 0x5F9EA0,
        "powderblue" => 0xB0E0E6,
        "lightblue" => 0xADD8E6,
        "skyblue" => 0x87CEEB,
        "lightskyblue" => 0x87CEFA,
        "deepskyblue" => 0x00BFFF,
        "dodgerblue" => 0x1E90FF,
        "cornflowerblue" => 0x6495ED,
        "royalblue" => 0x4169E1,
        "blue" => 0x0000FF,
        "mediumblue" => 0x0000CD,
        "darkblue" => 0x00008B,
        "navy" => 0x000080,
        "midnightblue" => 0x191970,

        // Purples, violets & magentas
        "lavender" => 0xE6E6FA,
        "thistle" => 0xD8BFD8,
        "plum" => 0xDDA0DD,
        "violet" => 0xEE82EE,
        "orchid" => 0xDA70D6,
        "mediumorchid" => 0xBA55D3,
        "darkorchid" => 0x9932CC,
        "fuchsia" | "magenta" => 0xFF00FF,
        "darkviolet" => 0x9400D3,
        "darkmagenta" => 0x8B008B,
        "purple" => 0x800080,
        "rebeccapurple" => 0x663399,
        "indigo" => 0x4B0082,
        "blueviolet" => 0x8A2BE2,
        "mediumpurple" => 0x9370DB,
        "mediumslateblue" => 0x7B68EE,
        "slateblue" => 0x6A5ACD,
        "darkslateblue" => 0x483D8B,

        _ => return None,
    };
    Some(Color::from_hex_u32(hex))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_and_named_colors() {
        assert_eq!(Color::parse("#f0a"), Some(Color::rgb(255, 0, 170)));
        assert_eq!(Color::parse("#f0a8"), Some(Color::rgba(255, 0, 170, 0x88)));
        assert_eq!(Color::parse("#123456"), Some(Color::rgb(0x12, 0x34, 0x56)));
        assert_eq!(
            Color::parse("#12345678"),
            Some(Color::rgba(0x12, 0x34, 0x56, 0x78))
        );
        assert_eq!(Color::parse("  #ABCDEF  ").unwrap().to_hex(), "#abcdef");
        assert_eq!(Color::rgba(1, 2, 3, 128).to_hex(), "#01020380");

        assert_eq!(Color::parse("transparent"), Some(Color::TRANSPARENT));
        assert_eq!(Color::parse("none"), None);
        assert_eq!(Color::parse("currentColor"), None);
        assert_eq!(
            Color::parse("RebeccaPurple"),
            Some(Color::rgb(102, 51, 153))
        );
        assert_eq!(
            Color::parse("cornflowerblue"),
            Some(Color::rgb(100, 149, 237))
        );
        assert_eq!(Color::parse("slategray"), Color::parse("slategrey"));
        assert_eq!(Color::parse("cyan"), Color::parse("aqua"));
        assert_eq!(Color::parse("magenta"), Color::parse("fuchsia"));
        assert_eq!(Color::parse("notacolor"), None);
    }

    #[test]
    fn rgb_and_hsl_parsing() {
        assert_eq!(
            Color::parse("rgb(255, 128, 0)"),
            Some(Color::rgb(255, 128, 0))
        );
        assert_eq!(
            Color::parse("rgba(100%, 50%, 0%, 0.5)"),
            Some(Color::rgba(255, 128, 0, 128))
        );
        assert_eq!(
            Color::parse("rgb(10 20 30 / 50%)"),
            Some(Color::rgba(10, 20, 30, 128))
        );
        assert_eq!(
            Color::parse("hsl(0, 100%, 50%)"),
            Some(Color::rgb(255, 0, 0))
        );
        assert_eq!(
            Color::parse("hsl(120deg, 100%, 50%)"),
            Some(Color::rgb(0, 255, 0))
        );
        assert_eq!(
            Color::parse("hsla(240, 100%, 50%, 0.25)"),
            Some(Color::rgba(0, 0, 255, 64))
        );
        assert_eq!(
            Color::parse("hsl(0.5turn 100% 50% / 100%)"),
            Some(Color::rgb(0, 255, 255))
        );
    }

    #[test]
    fn wcag_luminance_contrast_and_blend() {
        assert!((Color::BLACK.relative_luminance() - 0.0).abs() < 1e-12);
        assert!((Color::WHITE.relative_luminance() - 1.0).abs() < 1e-12);
        assert!((Color::contrast_ratio(Color::BLACK, Color::WHITE) - 21.0).abs() < 1e-9);
        assert!((Color::contrast_ratio(Color::WHITE, Color::BLACK) - 21.0).abs() < 1e-9);
        assert!((Color::contrast_ratio(Color::RED, Color::RED) - 1.0).abs() < 1e-9);

        // #767676 on white is the classic WCAG AA boundary (~4.54:1)
        let gray = Color::parse("#767676").unwrap();
        let ratio = Color::contrast_ratio(gray, Color::WHITE);
        assert!(ratio > 4.5 && ratio < 4.6, "ratio={ratio}");

        // Source-over blend: 50% black over white -> ~128 gray opaque
        let semi_black = Color::rgba(0, 0, 0, 128);
        let blended = Color::blend_over(semi_black, Color::WHITE);
        assert_eq!(blended.a, 255);
        assert!((blended.r as i32 - 127).abs() <= 1);
        assert_eq!(blended.r, blended.g);
        assert_eq!(blended.g, blended.b);

        // Transparent over transparent -> transparent
        assert_eq!(
            Color::blend_over(Color::TRANSPARENT, Color::TRANSPARENT),
            Color::TRANSPARENT
        );
    }
}
