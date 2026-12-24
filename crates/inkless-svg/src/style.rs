//! SVG presentation properties, `Paint`, style inheritance, inline style formatting, and CSS rules.

use inkless_font::{FontFamily, TextAnchor};
use inkless_geom::{LineCap, LineJoin};

use crate::color::Color;

/// SVG paint server or solid color reference.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Paint {
    None,
    Color(Color),
    /// Referenced paint server ID (without `#`, e.g. `"grad1"` from `url(#grad1)`).
    Url(String),
    CurrentColor,
}

impl Paint {
    /// Parses an SVG `fill` or `stroke` paint value.
    pub fn parse(s: &str) -> Option<Paint> {
        let trimmed = s.trim();
        if trimmed.is_empty() {
            return None;
        }
        let lower = trimmed.to_ascii_lowercase();
        if lower == "none" {
            return Some(Paint::None);
        }
        if lower == "currentcolor" {
            return Some(Paint::CurrentColor);
        }
        if lower.starts_with("url(") {
            return parse_url_id(trimmed).map(Paint::Url);
        }
        Color::parse(trimmed).map(Paint::Color)
    }

    /// Formats the paint as a valid SVG attribute/CSS value.
    pub fn to_svg_string(&self) -> String {
        match self {
            Paint::None => "none".to_string(),
            Paint::Color(c) => c.to_hex(),
            Paint::Url(id) => format!("url(#{})", id.trim_start_matches('#')),
            Paint::CurrentColor => "currentColor".to_string(),
        }
    }
}

/// SVG `fill-rule` / `clip-rule` algorithm.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub enum FillRule {
    #[default]
    NonZero,
    EvenOdd,
}

impl FillRule {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "nonzero" => Some(Self::NonZero),
            "evenodd" => Some(Self::EvenOdd),
            _ => None,
        }
    }
}

/// Extracts the element ID referenced by an SVG `url(#id)` expression (tolerating optional
/// quotes and fallback values such as `url("#grad1") #000`).
pub fn parse_url_id(s: &str) -> Option<String> {
    let trimmed = s.trim();
    let lower = trimmed.to_ascii_lowercase();
    if !lower.starts_with("url(") {
        return None;
    }
    let after_open = &trimmed[4..];
    let close_idx = after_open.find(')')?;
    let mut inner = after_open[..close_idx].trim();
    if (inner.starts_with('"') && inner.ends_with('"') && inner.len() >= 2)
        || (inner.starts_with('\'') && inner.ends_with('\'') && inner.len() >= 2)
    {
        inner = &inner[1..inner.len() - 1];
    }
    let id = inner.trim().strip_prefix('#')?;
    if id.is_empty() {
        None
    } else {
        Some(id.to_string())
    }
}

/// Parses an SVG length into CSS pixels at 96 DPI (per SVG 2 / Inkscape 1.x).
pub fn parse_svg_length(s: &str) -> Option<f64> {
    parse_svg_length_with_ref(s, 100.0, 16.0)
}

/// Parses an SVG length into CSS pixels at 96 DPI with reference dimension (for `%`)
/// and current `font_size` (for `em`).
pub fn parse_svg_length_with_ref(s: &str, ref_len: f64, font_size: f64) -> Option<f64> {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return None;
    }

    let bytes = trimmed.as_bytes();
    let mut idx = 0;
    if idx < bytes.len() && (bytes[idx] == b'+' || bytes[idx] == b'-') {
        idx += 1;
    }
    let mut has_digits = false;
    while idx < bytes.len() && bytes[idx].is_ascii_digit() {
        has_digits = true;
        idx += 1;
    }
    if idx < bytes.len() && bytes[idx] == b'.' {
        idx += 1;
        while idx < bytes.len() && bytes[idx].is_ascii_digit() {
            has_digits = true;
            idx += 1;
        }
    }
    if !has_digits {
        return None;
    }
    if idx < bytes.len() && (bytes[idx] == b'e' || bytes[idx] == b'E') {
        let exp_start = idx;
        idx += 1;
        if idx < bytes.len() && (bytes[idx] == b'+' || bytes[idx] == b'-') {
            idx += 1;
        }
        let mut exp_digits = false;
        while idx < bytes.len() && bytes[idx].is_ascii_digit() {
            exp_digits = true;
            idx += 1;
        }
        if !exp_digits {
            idx = exp_start;
        }
    }

    let num = trimmed[..idx].parse::<f64>().ok()?;
    if !num.is_finite() {
        return None;
    }
    let unit = trimmed[idx..].trim().to_ascii_lowercase();
    let px = match unit.as_str() {
        "" | "px" => num,
        "in" => num * 96.0,
        "cm" => num * (96.0 / 2.54),
        "mm" => num * (96.0 / 25.4),
        "pt" => num * (96.0 / 72.0),
        "pc" => num * 16.0,
        "em" => num * font_size,
        "ex" => num * font_size * 0.5,
        "rem" => num * 16.0,
        "%" => (num / 100.0) * ref_len,
        _ => return None,
    };
    Some(px)
}

/// Optional (un-inherited) SVG presentation properties for cascade & inheritance.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Style {
    pub fill: Option<Paint>,
    pub fill_opacity: Option<f64>,
    pub fill_rule: Option<FillRule>,
    pub stroke: Option<Paint>,
    pub stroke_width: Option<f64>,
    pub stroke_opacity: Option<f64>,
    pub stroke_linecap: Option<LineCap>,
    pub stroke_linejoin: Option<LineJoin>,
    pub stroke_miterlimit: Option<f64>,
    pub stroke_dasharray: Option<Vec<f64>>,
    pub stroke_dashoffset: Option<f64>,
    pub opacity: Option<f64>,
    pub display_none: Option<bool>,
    pub visibility_hidden: Option<bool>,
    pub font_size: Option<f64>,
    pub font_weight_bold: Option<bool>,
    pub font_style_italic: Option<bool>,
    pub font_family: Option<FontFamily>,
    pub text_anchor: Option<TextAnchor>,
    pub letter_spacing: Option<f64>,
    pub clip_path: Option<String>,
    pub mask: Option<String>,
    pub filter: Option<String>,
    pub marker_start: Option<String>,
    pub marker_mid: Option<String>,
    pub marker_end: Option<String>,
    pub color: Option<Color>,
}

impl Style {
    /// Parses an inline SVG/CSS `style="..."` string into a `Style`.
    pub fn from_inline(s: &str) -> Self {
        let mut style = Style::default();
        for (k, v) in parse_inline_style(s) {
            style.apply_property(&k, &v);
        }
        style
    }

    /// Applies a single CSS/SVG presentation property name/value pair onto this style.
    pub fn apply_property(&mut self, name: &str, raw_value: &str) {
        let key = name.trim().to_ascii_lowercase();
        let val = strip_important(raw_value).trim();
        if val.is_empty() || val.eq_ignore_ascii_case("inherit") {
            return;
        }

        match key.as_str() {
            "fill" => {
                if let Some(p) = Paint::parse(val) {
                    self.fill = Some(p);
                }
            }
            "fill-opacity" => {
                if let Some(v) = parse_unit_interval(val) {
                    self.fill_opacity = Some(v);
                }
            }
            "fill-rule" => {
                if let Some(r) = FillRule::parse(val) {
                    self.fill_rule = Some(r);
                }
            }
            "stroke" => {
                if let Some(p) = Paint::parse(val) {
                    self.stroke = Some(p);
                }
            }
            "stroke-width" => {
                if let Some(v) = parse_svg_length(val) {
                    self.stroke_width = Some(v.max(0.0));
                }
            }
            "stroke-opacity" => {
                if let Some(v) = parse_unit_interval(val) {
                    self.stroke_opacity = Some(v);
                }
            }
            "stroke-linecap" => match val.to_ascii_lowercase().as_str() {
                "butt" => self.stroke_linecap = Some(LineCap::Butt),
                "round" => self.stroke_linecap = Some(LineCap::Round),
                "square" => self.stroke_linecap = Some(LineCap::Square),
                _ => {}
            },
            "stroke-linejoin" => match val.to_ascii_lowercase().as_str() {
                "miter" => self.stroke_linejoin = Some(LineJoin::Miter),
                "round" => self.stroke_linejoin = Some(LineJoin::Round),
                "bevel" => self.stroke_linejoin = Some(LineJoin::Bevel),
                _ => {}
            },
            "stroke-miterlimit" => {
                if let Ok(v) = val.parse::<f64>() {
                    if v.is_finite() && v >= 1.0 {
                        self.stroke_miterlimit = Some(v);
                    }
                }
            }
            "stroke-dasharray" => {
                if val.eq_ignore_ascii_case("none") {
                    self.stroke_dasharray = Some(Vec::new());
                } else {
                    let nums: Vec<f64> = val
                        .split(|c: char| c.is_ascii_whitespace() || c == ',')
                        .filter(|s| !s.is_empty())
                        .filter_map(parse_svg_length)
                        .collect();
                    if !nums.is_empty() {
                        self.stroke_dasharray = Some(nums);
                    }
                }
            }
            "stroke-dashoffset" => {
                if let Some(v) = parse_svg_length(val) {
                    self.stroke_dashoffset = Some(v);
                }
            }
            "opacity" => {
                if let Some(v) = parse_unit_interval(val) {
                    self.opacity = Some(v);
                }
            }
            "display" => {
                self.display_none = Some(val.eq_ignore_ascii_case("none"));
            }
            "visibility" => match val.to_ascii_lowercase().as_str() {
                "hidden" | "collapse" => self.visibility_hidden = Some(true),
                "visible" => self.visibility_hidden = Some(false),
                _ => {}
            },
            "font-size" => {
                if let Some(v) = parse_font_size(val) {
                    self.font_size = Some(v);
                }
            }
            "font-weight" => {
                let lower = val.to_ascii_lowercase();
                if lower == "bold" || lower == "bolder" {
                    self.font_weight_bold = Some(true);
                } else if lower == "normal" || lower == "lighter" {
                    self.font_weight_bold = Some(false);
                } else if let Ok(num) = lower.parse::<f64>() {
                    self.font_weight_bold = Some(num >= 600.0);
                }
            }
            "font-style" => match val.to_ascii_lowercase().as_str() {
                "italic" | "oblique" => self.font_style_italic = Some(true),
                "normal" => self.font_style_italic = Some(false),
                _ => {}
            },
            "font-family" => {
                self.font_family = Some(parse_font_family(val));
            }
            "text-anchor" => match val.to_ascii_lowercase().as_str() {
                "start" => self.text_anchor = Some(TextAnchor::Start),
                "middle" => self.text_anchor = Some(TextAnchor::Middle),
                "end" => self.text_anchor = Some(TextAnchor::End),
                _ => {}
            },
            "letter-spacing" => {
                if val.eq_ignore_ascii_case("normal") {
                    self.letter_spacing = Some(0.0);
                } else if let Some(v) = parse_svg_length(val) {
                    self.letter_spacing = Some(v);
                }
            }
            "clip-path" => {
                self.clip_path = parse_ref_or_none(val);
            }
            "mask" => {
                self.mask = parse_ref_or_none(val);
            }
            "filter" => {
                self.filter = parse_ref_or_none(val);
            }
            "marker-start" => {
                self.marker_start = parse_ref_or_none(val);
            }
            "marker-mid" => {
                self.marker_mid = parse_ref_or_none(val);
            }
            "marker-end" => {
                self.marker_end = parse_ref_or_none(val);
            }
            "marker" => {
                let r = parse_ref_or_none(val);
                if r.is_some() {
                    self.marker_start = r.clone();
                    self.marker_mid = r.clone();
                    self.marker_end = r;
                }
            }
            "color" => {
                if let Some(c) = Color::parse(val) {
                    self.color = Some(c);
                }
            }
            _ => {}
        }
    }

    /// Merges all `Some(...)` fields from `higher` into `self` (higher specificity wins).
    pub fn merge_from(&mut self, higher: &Style) {
        if higher.fill.is_some() {
            self.fill = higher.fill.clone();
        }
        if higher.fill_opacity.is_some() {
            self.fill_opacity = higher.fill_opacity;
        }
        if higher.fill_rule.is_some() {
            self.fill_rule = higher.fill_rule;
        }
        if higher.stroke.is_some() {
            self.stroke = higher.stroke.clone();
        }
        if higher.stroke_width.is_some() {
            self.stroke_width = higher.stroke_width;
        }
        if higher.stroke_opacity.is_some() {
            self.stroke_opacity = higher.stroke_opacity;
        }
        if higher.stroke_linecap.is_some() {
            self.stroke_linecap = higher.stroke_linecap;
        }
        if higher.stroke_linejoin.is_some() {
            self.stroke_linejoin = higher.stroke_linejoin;
        }
        if higher.stroke_miterlimit.is_some() {
            self.stroke_miterlimit = higher.stroke_miterlimit;
        }
        if higher.stroke_dasharray.is_some() {
            self.stroke_dasharray = higher.stroke_dasharray.clone();
        }
        if higher.stroke_dashoffset.is_some() {
            self.stroke_dashoffset = higher.stroke_dashoffset;
        }
        if higher.opacity.is_some() {
            self.opacity = higher.opacity;
        }
        if higher.display_none.is_some() {
            self.display_none = higher.display_none;
        }
        if higher.visibility_hidden.is_some() {
            self.visibility_hidden = higher.visibility_hidden;
        }
        if higher.font_size.is_some() {
            self.font_size = higher.font_size;
        }
        if higher.font_weight_bold.is_some() {
            self.font_weight_bold = higher.font_weight_bold;
        }
        if higher.font_style_italic.is_some() {
            self.font_style_italic = higher.font_style_italic;
        }
        if higher.font_family.is_some() {
            self.font_family = higher.font_family;
        }
        if higher.text_anchor.is_some() {
            self.text_anchor = higher.text_anchor;
        }
        if higher.letter_spacing.is_some() {
            self.letter_spacing = higher.letter_spacing;
        }
        if higher.clip_path.is_some() {
            self.clip_path = higher.clip_path.clone();
        }
        if higher.mask.is_some() {
            self.mask = higher.mask.clone();
        }
        if higher.filter.is_some() {
            self.filter = higher.filter.clone();
        }
        if higher.marker_start.is_some() {
            self.marker_start = higher.marker_start.clone();
        }
        if higher.marker_mid.is_some() {
            self.marker_mid = higher.marker_mid.clone();
        }
        if higher.marker_end.is_some() {
            self.marker_end = higher.marker_end.clone();
        }
        if higher.color.is_some() {
            self.color = higher.color;
        }
    }
}

fn parse_font_family(val: &str) -> FontFamily {
    for raw_token in val.split(',') {
        let tok = raw_token
            .trim()
            .trim_matches(|c| c == '\'' || c == '"')
            .to_ascii_lowercase();
        if tok.is_empty() {
            continue;
        }
        if tok == "sans-serif"
            || tok.contains("sans")
            || tok == "arial"
            || tok == "helvetica"
            || tok == "inter"
        {
            return FontFamily::Sans;
        }
        if tok == "serif"
            || tok.contains("serif")
            || tok.contains("computer modern")
            || tok.contains("latin modern")
            || tok.contains("cmu")
            || tok.contains("times")
            || tok.contains("georgia")
            || tok.contains("garamond")
            || tok.contains("palatino")
            || tok.contains("cambria")
        {
            return FontFamily::Serif;
        }
    }
    FontFamily::Sans
}

/// Concrete resolved SVG presentation properties with SVG specification defaults.
#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedStyle {
    pub fill: Paint,
    pub fill_opacity: f64,
    pub fill_rule: FillRule,
    pub stroke: Paint,
    pub stroke_width: f64,
    pub stroke_opacity: f64,
    pub stroke_linecap: LineCap,
    pub stroke_linejoin: LineJoin,
    pub stroke_miterlimit: f64,
    pub stroke_dasharray: Vec<f64>,
    pub stroke_dashoffset: f64,
    /// Element's own opacity (not inherited directly in SVG).
    pub opacity: f64,
    /// Accumulated opacity including ancestor groups (`parent.effective_opacity * own_opacity`).
    pub effective_opacity: f64,
    pub display_none: bool,
    pub visibility_hidden: bool,
    pub font_size: f64,
    pub font_weight_bold: bool,
    pub font_style_italic: bool,
    pub font_family: FontFamily,
    pub text_anchor: TextAnchor,
    pub letter_spacing: f64,
    pub clip_path: Option<String>,
    pub mask: Option<String>,
    pub filter: Option<String>,
    pub marker_start: Option<String>,
    pub marker_mid: Option<String>,
    pub marker_end: Option<String>,
    pub color: Color,
}

impl Default for ResolvedStyle {
    fn default() -> Self {
        Self {
            fill: Paint::Color(Color::BLACK),
            fill_opacity: 1.0,
            fill_rule: FillRule::NonZero,
            stroke: Paint::None,
            stroke_width: 1.0,
            stroke_opacity: 1.0,
            stroke_linecap: LineCap::Butt,
            stroke_linejoin: LineJoin::Miter,
            stroke_miterlimit: 4.0,
            stroke_dasharray: Vec::new(),
            stroke_dashoffset: 0.0,
            opacity: 1.0,
            effective_opacity: 1.0,
            display_none: false,
            visibility_hidden: false,
            font_size: 16.0,
            font_weight_bold: false,
            font_style_italic: false,
            font_family: FontFamily::Sans,
            text_anchor: TextAnchor::Start,
            letter_spacing: 0.0,
            clip_path: None,
            mask: None,
            filter: None,
            marker_start: None,
            marker_mid: None,
            marker_end: None,
            color: Color::BLACK,
        }
    }
}

impl ResolvedStyle {
    /// Resolves a child element's `local` style against `self` (the parent's resolved style).
    ///
    /// Inheritable properties (`fill`, `stroke`, `font-*`, `visibility`, `marker-*`, `color`)
    /// fall back to `self`; non-inherited properties (`opacity`, `clip-path`, `mask`, `filter`)
    /// reset to defaults unless specified locally. `display_none` propagates down the subtree.
    pub fn resolve_child(&self, local: &Style) -> ResolvedStyle {
        let own_opacity = local.opacity.unwrap_or(1.0);
        let non_empty = |opt: &Option<String>| -> Option<String> {
            opt.as_ref().filter(|s| !s.is_empty()).cloned()
        };
        let inherit_ref =
            |local_opt: &Option<String>, parent_opt: &Option<String>| -> Option<String> {
                match local_opt {
                    Some(s) if s.is_empty() => None,
                    Some(s) => Some(s.clone()),
                    None => parent_opt.clone(),
                }
            };

        ResolvedStyle {
            fill: local.fill.clone().unwrap_or_else(|| self.fill.clone()),
            fill_opacity: local.fill_opacity.unwrap_or(self.fill_opacity),
            fill_rule: local.fill_rule.unwrap_or(self.fill_rule),
            stroke: local.stroke.clone().unwrap_or_else(|| self.stroke.clone()),
            stroke_width: local.stroke_width.unwrap_or(self.stroke_width),
            stroke_opacity: local.stroke_opacity.unwrap_or(self.stroke_opacity),
            stroke_linecap: local.stroke_linecap.unwrap_or(self.stroke_linecap),
            stroke_linejoin: local.stroke_linejoin.unwrap_or(self.stroke_linejoin),
            stroke_miterlimit: local.stroke_miterlimit.unwrap_or(self.stroke_miterlimit),
            stroke_dasharray: local
                .stroke_dasharray
                .clone()
                .unwrap_or_else(|| self.stroke_dasharray.clone()),
            stroke_dashoffset: local.stroke_dashoffset.unwrap_or(self.stroke_dashoffset),
            opacity: own_opacity,
            effective_opacity: (self.effective_opacity * own_opacity).clamp(0.0, 1.0),
            display_none: self.display_none || local.display_none.unwrap_or(false),
            visibility_hidden: local.visibility_hidden.unwrap_or(self.visibility_hidden),
            font_size: local.font_size.unwrap_or(self.font_size),
            font_weight_bold: local.font_weight_bold.unwrap_or(self.font_weight_bold),
            font_style_italic: local.font_style_italic.unwrap_or(self.font_style_italic),
            font_family: local.font_family.unwrap_or(self.font_family),
            text_anchor: local.text_anchor.unwrap_or(self.text_anchor),
            letter_spacing: local.letter_spacing.unwrap_or(self.letter_spacing),
            clip_path: non_empty(&local.clip_path),
            mask: non_empty(&local.mask),
            filter: non_empty(&local.filter),
            marker_start: inherit_ref(&local.marker_start, &self.marker_start),
            marker_mid: inherit_ref(&local.marker_mid, &self.marker_mid),
            marker_end: inherit_ref(&local.marker_end, &self.marker_end),
            color: local.color.unwrap_or(self.color),
        }
    }

    /// Resolves a solid `Color` from a `Paint` (handling `Paint::CurrentColor`), or `None` for
    /// `Paint::None` / `Paint::Url`.
    pub fn resolve_paint_color(&self, paint: &Paint) -> Option<Color> {
        match paint {
            Paint::Color(c) => Some(*c),
            Paint::CurrentColor => Some(self.color),
            Paint::None | Paint::Url(_) => None,
        }
    }

    /// Returns `true` if this element has a visible stroke (`stroke != None` and `stroke_width > 0`).
    pub fn has_visible_stroke(&self) -> bool {
        !matches!(self.stroke, Paint::None) && self.stroke_width > 0.0 && self.stroke_opacity > 0.0
    }
}

/// Parses an inline `style="k1:v1; k2:v2"` attribute into ordered `(property, value)` pairs.
pub fn parse_inline_style(s: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for decl in split_css_declarations(s) {
        if let Some((raw_k, raw_v)) = decl.split_once(':') {
            let k = raw_k.trim().to_ascii_lowercase();
            let v = raw_v.trim().to_string();
            if !k.is_empty() && !v.is_empty() {
                if let Some(existing) = out
                    .iter_mut()
                    .find(|(ek, _): &&mut (String, String)| ek == &k)
                {
                    existing.1 = v;
                } else {
                    out.push((k, v));
                }
            }
        }
    }
    out
}

/// Formats ordered `(property, value)` pairs into a compact SVG `style="..."` value.
pub fn format_inline_style(props: &[(String, String)]) -> String {
    let mut out = String::new();
    for (i, (k, v)) in props.iter().enumerate() {
        if i > 0 {
            out.push(';');
        }
        out.push_str(k);
        out.push(':');
        out.push_str(v);
    }
    out
}

/// A parsed simple CSS selector from an SVG `<style>` block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CssSelector {
    /// Element tag selector (e.g. `rect`, `text`).
    Tag(String),
    /// Class selector (e.g. `.primary`).
    Class(String),
    /// ID selector (e.g. `#hero`).
    Id(String),
    /// Combined tag + class selector (e.g. `path.accent`).
    TagClass(String, String),
    /// Universal selector (`*`).
    Universal,
}

impl CssSelector {
    /// CSS specificity tuple `(ids, classes, tags)`.
    pub fn specificity(&self) -> (u32, u32, u32) {
        match self {
            CssSelector::Id(_) => (1, 0, 0),
            CssSelector::TagClass(_, _) => (0, 1, 1),
            CssSelector::Class(_) => (0, 1, 0),
            CssSelector::Tag(_) => (0, 0, 1),
            CssSelector::Universal => (0, 0, 0),
        }
    }

    /// Returns `true` if this selector matches an element with the given tag, id, and `class` attribute.
    pub fn matches(&self, tag: &str, id: Option<&str>, class_attr: Option<&str>) -> bool {
        match self {
            CssSelector::Universal => true,
            CssSelector::Tag(t) => t == tag,
            CssSelector::Id(target) => id == Some(target.as_str()),
            CssSelector::Class(cls) => class_attr
                .map(|c| c.split_whitespace().any(|tok| tok == cls))
                .unwrap_or(false),
            CssSelector::TagClass(t, cls) => {
                t == tag
                    && class_attr
                        .map(|c| c.split_whitespace().any(|tok| tok == cls))
                        .unwrap_or(false)
            }
        }
    }
}

/// A parsed CSS rule from an SVG `<style>` element.
#[derive(Clone, Debug, PartialEq)]
pub struct CssRule {
    pub selectors: Vec<CssSelector>,
    pub declarations: Vec<(String, String)>,
    pub style: Style,
}

/// Parses CSS rules inside an SVG `<style>` block (supporting `.class`, `#id`, `tag`, `tag.class`, `*`).
pub fn parse_css_rules(css: &str) -> Vec<CssRule> {
    let cleaned = strip_css_comments(css);
    let mut rules = Vec::new();
    let bytes = cleaned.as_bytes();
    let len = bytes.len();
    let mut pos = 0;

    while pos < len {
        while pos < len && bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        if pos >= len {
            break;
        }

        // Skip @-rules (e.g., @import, @media, @font-face) cleanly.
        if bytes[pos] == b'@' {
            while pos < len && bytes[pos] != b'{' && bytes[pos] != b';' {
                pos += 1;
            }
            if pos < len && bytes[pos] == b';' {
                pos += 1;
            } else if pos < len && bytes[pos] == b'{' {
                let mut depth = 1usize;
                pos += 1;
                while pos < len && depth > 0 {
                    if bytes[pos] == b'{' {
                        depth += 1;
                    } else if bytes[pos] == b'}' {
                        depth -= 1;
                    }
                    pos += 1;
                }
            }
            continue;
        }

        let sel_start = pos;
        while pos < len && bytes[pos] != b'{' {
            pos += 1;
        }
        if pos >= len {
            break;
        }
        let sel_text = &cleaned[sel_start..pos];
        pos += 1; // consume '{'

        let body_start = pos;
        let mut depth = 1usize;
        while pos < len && depth > 0 {
            if bytes[pos] == b'{' {
                depth += 1;
            } else if bytes[pos] == b'}' {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            pos += 1;
        }
        let body_text = &cleaned[body_start..pos];
        if pos < len && bytes[pos] == b'}' {
            pos += 1;
        }

        let selectors: Vec<CssSelector> = sel_text
            .split(',')
            .filter_map(|part| parse_single_selector(part.trim()))
            .collect();
        if selectors.is_empty() {
            continue;
        }

        let declarations = parse_inline_style(body_text);
        let mut style = Style::default();
        for (k, v) in &declarations {
            style.apply_property(k, v);
        }
        rules.push(CssRule {
            selectors,
            declarations,
            style,
        });
    }

    rules
}

fn parse_single_selector(s: &str) -> Option<CssSelector> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    // For compound/descendant selectors like `g .foo`, keep the rightmost simple selector
    // only if there are no combinators; simple selectors are the primary target.
    if s.contains(char::is_whitespace) || s.contains('>') || s.contains('+') || s.contains('~') {
        return None;
    }
    if s == "*" {
        return Some(CssSelector::Universal);
    }
    if let Some(id) = s.strip_prefix('#') {
        if !id.is_empty() {
            return Some(CssSelector::Id(id.to_string()));
        }
        return None;
    }
    if let Some(cls) = s.strip_prefix('.') {
        if !cls.is_empty() {
            return Some(CssSelector::Class(cls.to_string()));
        }
        return None;
    }
    if let Some((tag, cls)) = s.split_once('.') {
        if !tag.is_empty() && !cls.is_empty() && !cls.contains('.') {
            return Some(CssSelector::TagClass(tag.to_string(), cls.to_string()));
        }
        return None;
    }
    if !s.contains(':') && !s.contains('[') {
        return Some(CssSelector::Tag(s.to_string()));
    }
    None
}

fn strip_css_comments(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let bytes = css.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    while i < len {
        if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            if i + 1 < len {
                i += 2;
            } else {
                break;
            }
        } else {
            let ch = css[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

fn split_css_declarations(s: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut in_quote: Option<u8> = None;
    let mut paren_depth: usize = 0;
    let bytes = s.as_bytes();

    for (i, &b) in bytes.iter().enumerate() {
        if let Some(q) = in_quote {
            if b == q {
                in_quote = None;
            }
            continue;
        }
        match b {
            b'"' | b'\'' => in_quote = Some(b),
            b'(' => paren_depth += 1,
            b')' => paren_depth = paren_depth.saturating_sub(1),
            b';' if paren_depth == 0 => {
                parts.push(&s[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    if start < s.len() {
        parts.push(&s[start..]);
    }
    parts
}

fn strip_important(val: &str) -> &str {
    let trimmed = val.trim();
    if let Some(idx) = trimmed.to_ascii_lowercase().rfind("!important") {
        trimmed[..idx].trim()
    } else {
        trimmed
    }
}

fn parse_unit_interval(s: &str) -> Option<f64> {
    let s = s.trim();
    let v = if let Some(pct) = s.strip_suffix('%') {
        pct.trim().parse::<f64>().ok()? / 100.0
    } else {
        s.parse::<f64>().ok()?
    };
    if !v.is_finite() {
        return None;
    }
    Some(v.clamp(0.0, 1.0))
}

fn parse_font_size(s: &str) -> Option<f64> {
    let lower = s.trim().to_ascii_lowercase();
    match lower.as_str() {
        "xx-small" => Some(9.0),
        "x-small" => Some(10.0),
        "small" => Some(13.0),
        "medium" => Some(16.0),
        "large" => Some(18.0),
        "x-large" => Some(24.0),
        "xx-large" => Some(32.0),
        _ => parse_svg_length(s).filter(|&v| v > 0.0),
    }
}

/// Parses `none` as `Some("")` (explicit clear) and `url(#id)` as `Some(id)`.
fn parse_ref_or_none(s: &str) -> Option<String> {
    if s.eq_ignore_ascii_case("none") {
        return Some(String::new());
    }
    parse_url_id(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paint_and_length_parsing() {
        assert_eq!(Paint::parse("none"), Some(Paint::None));
        assert_eq!(Paint::parse("currentColor"), Some(Paint::CurrentColor));
        assert_eq!(
            Paint::parse("url(#grad1)"),
            Some(Paint::Url("grad1".to_string()))
        );
        assert_eq!(
            Paint::parse("url('#clip-a') #ff0000"),
            Some(Paint::Url("clip-a".to_string()))
        );
        assert_eq!(Paint::parse("#ff0000"), Some(Paint::Color(Color::RED)));

        assert!((parse_svg_length("96px").unwrap() - 96.0).abs() < 1e-9);
        assert!((parse_svg_length("1in").unwrap() - 96.0).abs() < 1e-9);
        assert!((parse_svg_length("25.4mm").unwrap() - 96.0).abs() < 1e-9);
        assert!((parse_svg_length("2.54cm").unwrap() - 96.0).abs() < 1e-9);
        assert!((parse_svg_length("72pt").unwrap() - 96.0).abs() < 1e-9);
        assert!((parse_svg_length("6pc").unwrap() - 96.0).abs() < 1e-9);
    }

    #[test]
    fn inline_style_and_css_rules() {
        let props = parse_inline_style("fill: #112233; stroke-width: 2.5px; opacity: 0.8;");
        assert_eq!(props.len(), 3);
        assert_eq!(
            format_inline_style(&props),
            "fill:#112233;stroke-width:2.5px;opacity:0.8"
        );

        let css = r#"
            /* header style */
            .accent, #title { fill: #0055ff; font-weight: bold; }
            rect { stroke: red; stroke-width: 3; }
            path.badge { fill-rule: evenodd; }
        "#;
        let rules = parse_css_rules(css);
        assert_eq!(rules.len(), 3);
        assert_eq!(rules[0].selectors.len(), 2);
        assert!(rules[0].selectors[0].matches("rect", None, Some("btn accent")));
        assert!(rules[0].selectors[1].matches("text", Some("title"), None));
        assert_eq!(rules[0].style.font_weight_bold, Some(true));
        assert_eq!(rules[2].style.fill_rule, Some(FillRule::EvenOdd));
    }

    #[test]
    fn style_inheritance_and_defaults() {
        let root = ResolvedStyle::default();
        assert_eq!(root.fill, Paint::Color(Color::BLACK));
        assert_eq!(root.stroke, Paint::None);
        assert_eq!(root.stroke_width, 1.0);
        assert_eq!(root.font_size, 16.0);

        let parent_local = Style::from_inline("fill: red; opacity: 0.5; clip-path: url(#c1);");
        let parent = root.resolve_child(&parent_local);
        assert_eq!(parent.fill, Paint::Color(Color::RED));
        assert_eq!(parent.opacity, 0.5);
        assert_eq!(parent.effective_opacity, 0.5);
        assert_eq!(parent.clip_path.as_deref(), Some("c1"));

        // Child inherits fill, does NOT inherit clip-path or own opacity, multiplies effective_opacity.
        let child_local = Style::from_inline("stroke: blue; opacity: 0.5;");
        let child = parent.resolve_child(&child_local);
        assert_eq!(child.fill, Paint::Color(Color::RED));
        assert_eq!(child.stroke, Paint::Color(Color::BLUE));
        assert_eq!(child.opacity, 0.5);
        assert!((child.effective_opacity - 0.25).abs() < 1e-12);
        assert_eq!(child.clip_path, None);
    }
}
