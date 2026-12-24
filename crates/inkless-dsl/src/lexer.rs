//! Lexer for `inkless-dsl` supporting `#` and `//` comments, numbers, strings, booleans,
//! identifiers, punctuation, pipe/comparison/arithmetic operators, and statement newlines.

use crate::ast::Span;

#[derive(Clone, Debug, PartialEq)]
pub enum TokenKind {
    Number(f64),
    Str(String),
    Bool(bool),
    Ident(String),
    Assert,
    LParen,
    RParen,
    LBracket,
    RBracket,
    Comma,
    Dot,
    Semi,
    Newline,
    Pipe,
    Eq,
    EqEq,
    BangEq,
    Lt,
    LtEq,
    Gt,
    GtEq,
    AndAnd,
    OrOr,
    Bang,
    Plus,
    Minus,
    Star,
    Slash,
    Eof,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

/// Tokenizes an `inkless-dsl` source string into a stream ending with [`TokenKind::Eof`].
pub fn tokenize(src: &str) -> Result<Vec<Token>, String> {
    let mut tokens = Vec::new();
    let chars: Vec<char> = src.chars().collect();
    let len = chars.len();
    let mut i = 0;
    let mut line = 1usize;
    let mut col = 1usize;

    while i < len {
        let ch = chars[i];

        // Horizontal whitespace
        if ch == ' ' || ch == '\t' || ch == '\r' {
            i += 1;
            col += 1;
            continue;
        }

        // Newline
        if ch == '\n' {
            let span = Span { line, col };
            tokens.push(Token {
                kind: TokenKind::Newline,
                span,
            });
            i += 1;
            line += 1;
            col = 1;
            continue;
        }

        // '#' line comment
        if ch == '#' {
            while i < len && chars[i] != '\n' {
                i += 1;
                col += 1;
            }
            continue;
        }

        // '//' line comment
        if ch == '/' && i + 1 < len && chars[i + 1] == '/' {
            while i < len && chars[i] != '\n' {
                i += 1;
                col += 1;
            }
            continue;
        }

        let span = Span { line, col };

        // String literal ("..." or '...')
        if ch == '"' || ch == '\'' {
            let quote = ch;
            i += 1;
            col += 1;
            let mut s = String::new();
            let mut closed = false;
            while i < len {
                let c = chars[i];
                if c == '\\' {
                    i += 1;
                    col += 1;
                    if i >= len {
                        return Err(format!(
                            "unterminated escape in string at {}:{}",
                            span.line, span.col
                        ));
                    }
                    let esc = chars[i];
                    match esc {
                        'n' => s.push('\n'),
                        'r' => s.push('\r'),
                        't' => s.push('\t'),
                        '\\' => s.push('\\'),
                        '"' => s.push('"'),
                        '\'' => s.push('\''),
                        other => s.push(other),
                    }
                    i += 1;
                    col += 1;
                } else if c == quote {
                    i += 1;
                    col += 1;
                    closed = true;
                    break;
                } else {
                    if c == '\n' {
                        line += 1;
                        col = 1;
                    } else {
                        col += 1;
                    }
                    s.push(c);
                    i += 1;
                }
            }
            if !closed {
                return Err(format!(
                    "unterminated string literal starting at {}:{}",
                    span.line, span.col
                ));
            }
            tokens.push(Token {
                kind: TokenKind::Str(s),
                span,
            });
            continue;
        }

        // Number literal (integer, decimal, or scientific)
        if ch.is_ascii_digit() || (ch == '.' && i + 1 < len && chars[i + 1].is_ascii_digit()) {
            let start = i;
            let mut has_dot = false;
            while i < len && chars[i].is_ascii_digit() {
                i += 1;
                col += 1;
            }
            if i < len && chars[i] == '.' {
                // Only consume '.' as decimal point if followed by a digit (avoids `10.w` ambiguity)
                if i + 1 < len && chars[i + 1].is_ascii_digit() {
                    has_dot = true;
                    i += 1;
                    col += 1;
                    while i < len && chars[i].is_ascii_digit() {
                        i += 1;
                        col += 1;
                    }
                }
            }
            if i < len && (chars[i] == 'e' || chars[i] == 'E') {
                let save_i = i;
                let save_col = col;
                i += 1;
                col += 1;
                if i < len && (chars[i] == '+' || chars[i] == '-') {
                    i += 1;
                    col += 1;
                }
                let exp_start = i;
                while i < len && chars[i].is_ascii_digit() {
                    i += 1;
                    col += 1;
                }
                if i == exp_start {
                    i = save_i;
                    col = save_col;
                }
            }
            let raw: String = chars[start..i].iter().collect();
            let _ = has_dot;
            let val = raw
                .parse::<f64>()
                .map_err(|_| format!("invalid number '{raw}' at {}:{}", span.line, span.col))?;
            tokens.push(Token {
                kind: TokenKind::Number(val),
                span,
            });
            continue;
        }

        // Identifier or keyword
        if ch.is_ascii_alphabetic() || ch == '_' {
            let start = i;
            while i < len && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                i += 1;
                col += 1;
            }
            let word: String = chars[start..i].iter().collect();
            let kind = match word.as_str() {
                "true" => TokenKind::Bool(true),
                "false" => TokenKind::Bool(false),
                "assert" => TokenKind::Assert,
                _ => TokenKind::Ident(word),
            };
            tokens.push(Token { kind, span });
            continue;
        }

        // Two-character operators
        let next = chars.get(i + 1).copied();
        let two = match (ch, next) {
            ('=', Some('=')) => Some(TokenKind::EqEq),
            ('!', Some('=')) => Some(TokenKind::BangEq),
            ('<', Some('=')) => Some(TokenKind::LtEq),
            ('>', Some('=')) => Some(TokenKind::GtEq),
            ('&', Some('&')) => Some(TokenKind::AndAnd),
            ('|', Some('|')) => Some(TokenKind::OrOr),
            _ => None,
        };
        if let Some(kind) = two {
            tokens.push(Token { kind, span });
            i += 2;
            col += 2;
            continue;
        }

        // Single-character punctuation & operators
        let single = match ch {
            '(' => TokenKind::LParen,
            ')' => TokenKind::RParen,
            '[' => TokenKind::LBracket,
            ']' => TokenKind::RBracket,
            ',' => TokenKind::Comma,
            '.' => TokenKind::Dot,
            ';' => TokenKind::Semi,
            '|' => TokenKind::Pipe,
            '=' => TokenKind::Eq,
            '<' => TokenKind::Lt,
            '>' => TokenKind::Gt,
            '!' => TokenKind::Bang,
            '+' => TokenKind::Plus,
            '-' => TokenKind::Minus,
            '*' => TokenKind::Star,
            '/' => TokenKind::Slash,
            other => {
                return Err(format!(
                    "unexpected character '{other}' at {}:{}",
                    span.line, span.col
                ));
            }
        };
        tokens.push(Token { kind: single, span });
        i += 1;
        col += 1;
    }

    tokens.push(Token {
        kind: TokenKind::Eof,
        span: Span { line, col },
    });
    Ok(tokens)
}
