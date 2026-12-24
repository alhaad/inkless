//! Pure-Rust XML parser and entity escaping helpers for SVG documents.

use crate::dom::{Element, Node};

/// Parses an XML document string and returns its root [`Element`].
///
/// Supports XML prologs (`<?xml ...?>`), `<!DOCTYPE ...>` declarations (including internal
/// subsets), comments (`<!-- ... -->`), CDATA sections (`<![CDATA[...]]>`), XML entities
/// (`&amp;`, `&lt;`, `&gt;`, `&quot;`, `&apos;`, `&#...;`, `&#x...;`), namespace-prefixed
/// tags and attributes, and self-closing tags. Preserves exact attribute order.
pub fn parse_xml(input: &str) -> Result<Element, String> {
    let trimmed_bom = input.strip_prefix('\u{FEFF}').unwrap_or(input);
    let mut parser = XmlParser::new(trimmed_bom);
    parser.parse_document()
}

/// Decodes standard XML named and numeric character entities in `s`.
pub fn unescape_xml(s: &str) -> Result<String, String> {
    if !s.contains('&') {
        return Ok(s.to_string());
    }
    let mut out = String::with_capacity(s.len());
    let bytes = s.as_bytes();
    let len = bytes.len();
    let mut i = 0;

    while i < len {
        if bytes[i] == b'&' {
            let semi = s[i + 1..].find(';');
            if let Some(rel_semi) = semi {
                let entity = &s[i + 1..i + 1 + rel_semi];
                match decode_entity(entity) {
                    Some(ch) => {
                        out.push(ch);
                        i = i + 1 + rel_semi + 1;
                        continue;
                    }
                    None => {
                        return Err(format!("unknown XML entity '&{entity};'"));
                    }
                }
            } else {
                return Err("unterminated XML entity starting with '&'".to_string());
            }
        }
        let ch = s[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    Ok(out)
}

/// Escapes special XML characters for text node content (`&`, `<`, `>`).
pub fn escape_xml_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Escapes special XML characters for double-quoted attribute values (`&`, `<`, `>`, `"`).
pub fn escape_xml_attr(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(ch),
        }
    }
    out
}

fn decode_entity(entity: &str) -> Option<char> {
    match entity {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        _ => {
            let rest = entity.strip_prefix('#')?;
            let code = if let Some(hex) = rest.strip_prefix('x').or_else(|| rest.strip_prefix('X'))
            {
                u32::from_str_radix(hex, 16).ok()?
            } else {
                rest.parse::<u32>().ok()?
            };
            char::from_u32(code)
        }
    }
}

struct XmlParser<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> XmlParser<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            src,
            bytes: src.as_bytes(),
            pos: 0,
        }
    }

    fn line_col(&self, offset: usize) -> (usize, usize) {
        let mut line = 1usize;
        let mut col = 1usize;
        let clamped = offset.min(self.bytes.len());
        for &b in &self.bytes[..clamped] {
            if b == b'\n' {
                line += 1;
                col = 1;
            } else {
                col += 1;
            }
        }
        (line, col)
    }

    fn err_at(&self, offset: usize, msg: impl std::fmt::Display) -> String {
        let (line, col) = self.line_col(offset);
        format!("XML parse error at line {line}, column {col}: {msg}")
    }

    fn err(&self, msg: impl std::fmt::Display) -> String {
        self.err_at(self.pos, msg)
    }

    fn rest(&self) -> &'a str {
        &self.src[self.pos..]
    }

    fn is_eof(&self) -> bool {
        self.pos >= self.bytes.len()
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn starts_with(&self, pat: &str) -> bool {
        self.rest().starts_with(pat)
    }

    fn skip_ws(&mut self) {
        while let Some(b) = self.peek() {
            if b.is_ascii_whitespace() {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn parse_document(&mut self) -> Result<Element, String> {
        self.skip_misc()?;
        if self.is_eof() {
            return Err(self.err("empty XML document"));
        }
        if self.peek() != Some(b'<') {
            return Err(self.err("expected root element starting with '<'"));
        }
        let root = self.parse_element(false)?;
        self.skip_misc()?;
        if !self.is_eof() {
            return Err(self.err("unexpected trailing content after root element"));
        }
        Ok(root)
    }

    fn skip_misc(&mut self) -> Result<(), String> {
        loop {
            self.skip_ws();
            if self.starts_with("<?") {
                self.skip_pi()?;
            } else if self.starts_with("<!--") {
                self.skip_comment()?;
            } else if self.starts_with("<!DOCTYPE") || self.starts_with("<!doctype") {
                self.skip_doctype()?;
            } else {
                break;
            }
        }
        Ok(())
    }

    fn skip_pi(&mut self) -> Result<(), String> {
        let start = self.pos;
        self.pos += 2; // "<?"
        if let Some(rel) = self.rest().find("?>") {
            self.pos += rel + 2;
            Ok(())
        } else {
            Err(self.err_at(start, "unterminated processing instruction '<?'"))
        }
    }

    fn skip_comment(&mut self) -> Result<(), String> {
        let start = self.pos;
        self.pos += 4; // "<!--"
        if let Some(rel) = self.rest().find("-->") {
            self.pos += rel + 3;
            Ok(())
        } else {
            Err(self.err_at(start, "unterminated XML comment '<!--'"))
        }
    }

    fn skip_doctype(&mut self) -> Result<(), String> {
        let start = self.pos;
        self.pos += 9; // "<!DOCTYPE"
        let mut bracket_depth = 0usize;
        let mut quote: Option<u8> = None;

        while let Some(b) = self.peek() {
            self.pos += 1;
            if let Some(q) = quote {
                if b == q {
                    quote = None;
                }
                continue;
            }
            match b {
                b'"' | b'\'' => quote = Some(b),
                b'[' => bracket_depth += 1,
                b']' => bracket_depth = bracket_depth.saturating_sub(1),
                b'>' if bracket_depth == 0 => return Ok(()),
                _ => {}
            }
        }
        Err(self.err_at(start, "unterminated DOCTYPE declaration"))
    }

    fn parse_cdata(&mut self) -> Result<String, String> {
        let start = self.pos;
        self.pos += 9; // "<![CDATA["
        if let Some(rel) = self.rest().find("]]>") {
            let text = self.rest()[..rel].to_string();
            self.pos += rel + 3;
            Ok(text)
        } else {
            Err(self.err_at(start, "unterminated CDATA section"))
        }
    }

    fn parse_name(&mut self) -> Result<String, String> {
        let start = self.pos;
        while let Some(b) = self.peek() {
            if is_name_char(b, self.pos == start) {
                self.pos += 1;
            } else {
                break;
            }
        }
        if self.pos == start {
            return Err(self.err("expected XML name"));
        }
        Ok(self.src[start..self.pos].to_string())
    }

    fn parse_attr_value(&mut self) -> Result<String, String> {
        let quote = match self.peek() {
            Some(b'"') => b'"',
            Some(b'\'') => b'\'',
            _ => return Err(self.err("expected '\"' or '\\'' to start attribute value")),
        };
        let start_quote = self.pos;
        self.pos += 1;
        let val_start = self.pos;
        while let Some(b) = self.peek() {
            if b == quote {
                let raw = &self.src[val_start..self.pos];
                self.pos += 1;
                return unescape_xml(raw).map_err(|e| self.err_at(val_start, e));
            }
            self.pos += 1;
        }
        Err(self.err_at(start_quote, "unterminated attribute value"))
    }

    fn parse_element(&mut self, preserve_ws_parent: bool) -> Result<Element, String> {
        let open_pos = self.pos;
        if self.peek() != Some(b'<') {
            return Err(self.err("expected '<'"));
        }
        self.pos += 1;

        let tag = self.parse_name()?;
        let mut attrs = Vec::new();

        loop {
            self.skip_ws();
            if self.is_eof() {
                return Err(self.err_at(open_pos, format!("unclosed start tag '<{tag}'")));
            }
            if self.starts_with("/>") {
                self.pos += 2;
                return Ok(Element {
                    tag,
                    attrs,
                    children: Vec::new(),
                });
            }
            if self.peek() == Some(b'>') {
                self.pos += 1;
                break;
            }

            let attr_name = self.parse_name()?;
            self.skip_ws();
            if self.peek() != Some(b'=') {
                return Err(self.err(format!("expected '=' after attribute '{attr_name}'")));
            }
            self.pos += 1;
            self.skip_ws();
            let attr_val = self.parse_attr_value()?;
            attrs.push((attr_name, attr_val));
        }

        let preserve_ws = preserve_ws_parent || is_text_preserving_tag(&tag);
        let mut children: Vec<Node> = Vec::new();

        loop {
            if self.is_eof() {
                return Err(self.err_at(open_pos, format!("missing closing tag '</{tag}>'")));
            }

            if self.peek() == Some(b'<') {
                if self.starts_with("</") {
                    let close_pos = self.pos;
                    self.pos += 2;
                    let close_tag = self.parse_name()?;
                    self.skip_ws();
                    if self.peek() != Some(b'>') {
                        return Err(self.err(format!("expected '>' to close tag '</{close_tag}'")));
                    }
                    self.pos += 1;
                    if close_tag != tag {
                        return Err(self.err_at(
                            close_pos,
                            format!("mismatched closing tag '</{close_tag}>', expected '</{tag}>'"),
                        ));
                    }
                    break;
                } else if self.starts_with("<!--") {
                    self.skip_comment()?;
                } else if self.starts_with("<![CDATA[") {
                    let cdata = self.parse_cdata()?;
                    push_text_node(&mut children, cdata, preserve_ws);
                } else if self.starts_with("<?") {
                    self.skip_pi()?;
                } else {
                    let child = self.parse_element(preserve_ws)?;
                    children.push(Node::Element(child));
                }
            } else {
                let text_start = self.pos;
                while let Some(b) = self.peek() {
                    if b == b'<' {
                        break;
                    }
                    self.pos += 1;
                }
                let raw = &self.src[text_start..self.pos];
                let decoded = unescape_xml(raw).map_err(|e| self.err_at(text_start, e))?;
                push_text_node(&mut children, decoded, preserve_ws);
            }
        }

        Ok(Element {
            tag,
            attrs,
            children,
        })
    }
}

fn push_text_node(children: &mut Vec<Node>, text: String, preserve_ws: bool) {
    if !preserve_ws && text.trim().is_empty() {
        return;
    }
    if text.is_empty() {
        return;
    }
    if let Some(Node::Text(prev)) = children.last_mut() {
        prev.push_str(&text);
    } else {
        children.push(Node::Text(text));
    }
}

fn is_text_preserving_tag(tag: &str) -> bool {
    matches!(
        tag,
        "text" | "tspan" | "textPath" | "style" | "title" | "desc"
    )
}

#[inline]
fn is_name_char(b: u8, first: bool) -> bool {
    if b.is_ascii_alphabetic() || b == b'_' || b == b':' || b >= 0x80 {
        return true;
    }
    if !first && (b.is_ascii_digit() || b == b'-' || b == b'.') {
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_prolog_doctype_namespaces_cdata_and_entities() {
        let svg = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE svg PUBLIC "-//W3C//DTD SVG 1.1//EN" "http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd" [
  <!ENTITY ns_svg "http://www.w3.org/2000/svg">
]>
<!-- leading comment -->
<svg xmlns="http://www.w3.org/2000/svg" xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape" width="200" height="100">
  <style><![CDATA[.cls { fill: #123456; } /* <raw> & safe */]]></style>
  <g id="layer1" inkscape:groupmode="layer" inkscape:label="Main &amp; Layer">
    <text id="t1" x="10" y="20">A &lt; B &amp; &#65; &#x42; &quot;ok&quot; &apos;yes&apos;</text>
    <rect id="r1" x="0" y="0" width="50" height="50"/>
  </g>
</svg>"#;

        let root = parse_xml(svg).expect("valid xml");
        assert_eq!(root.tag, "svg");
        assert_eq!(
            root.attrs[0],
            (
                "xmlns".to_string(),
                "http://www.w3.org/2000/svg".to_string()
            )
        );
        assert_eq!(root.attrs[2], ("width".to_string(), "200".to_string()));
        assert_eq!(root.children.len(), 2);

        if let Node::Element(style_el) = &root.children[0] {
            assert_eq!(style_el.tag, "style");
            assert!(style_el.text_content().contains("<raw> & safe"));
        } else {
            panic!("expected style element");
        }

        if let Node::Element(layer) = &root.children[1] {
            assert_eq!(layer.attr("inkscape:label"), Some("Main & Layer"));
            if let Node::Element(text) = &layer.children[0] {
                assert_eq!(text.text_content(), "A < B & A B \"ok\" 'yes'");
            } else {
                panic!("expected text element");
            }
        } else {
            panic!("expected g element");
        }
    }

    #[test]
    fn reports_line_and_column_on_errors() {
        let bad = "<svg>\n  <rect>\n  </circle>\n</svg>";
        let err = parse_xml(bad).unwrap_err();
        assert!(err.contains("line 3"), "err={err}");
        assert!(err.contains("mismatched"), "err={err}");

        let unclosed = "<svg><g></svg>";
        assert!(parse_xml(unclosed).is_err());

        let bad_comment = "<svg><!-- oops</svg>";
        assert!(parse_xml(bad_comment).is_err());
    }
}
