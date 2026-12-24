//! Recursive-descent parser for `inkless-dsl`.

use crate::ast::{BinOp, CallArg, Expr, Script, Span, Stmt, UnaryOp};
use crate::lexer::{tokenize, Token, TokenKind};

/// Parses an `inkless-dsl` script string into a [`Script`] AST.
pub fn parse_script(src: &str) -> Result<Script, String> {
    let tokens = tokenize(src)?;
    let mut parser = Parser { tokens, pos: 0 };
    parser.parse_program()
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> &Token {
        &self.tokens[self.pos]
    }

    fn peek_offset(&self, offset: usize) -> &Token {
        let idx = (self.pos + offset).min(self.tokens.len() - 1);
        &self.tokens[idx]
    }

    fn advance(&mut self) -> &Token {
        let tok = &self.tokens[self.pos];
        if self.pos + 1 < self.tokens.len() {
            self.pos += 1;
        }
        tok
    }

    fn skip_separators(&mut self) {
        while matches!(self.peek().kind, TokenKind::Newline | TokenKind::Semi) {
            self.advance();
        }
    }

    fn skip_newlines(&mut self) {
        while matches!(self.peek().kind, TokenKind::Newline) {
            self.advance();
        }
    }

    /// Returns `true` if the next non-newline token is `TokenKind::Pipe`.
    fn next_non_newline_is_pipe(&self) -> bool {
        let mut idx = self.pos;
        while idx < self.tokens.len() && matches!(self.tokens[idx].kind, TokenKind::Newline) {
            idx += 1;
        }
        idx < self.tokens.len() && matches!(self.tokens[idx].kind, TokenKind::Pipe)
    }

    fn expect(&mut self, expected: TokenKind, label: &str) -> Result<Span, String> {
        let tok = self.peek().clone();
        if tok.kind == expected {
            self.advance();
            Ok(tok.span)
        } else {
            Err(format!(
                "expected {label} at {}:{}, found {:?}",
                tok.span.line, tok.span.col, tok.kind
            ))
        }
    }

    fn parse_program(&mut self) -> Result<Script, String> {
        let mut stmts = Vec::new();
        loop {
            self.skip_separators();
            if matches!(self.peek().kind, TokenKind::Eof) {
                break;
            }
            stmts.push(self.parse_stmt()?);
            // Statements must end with newline, semicolon, or EOF
            if !matches!(
                self.peek().kind,
                TokenKind::Newline | TokenKind::Semi | TokenKind::Eof
            ) {
                let tok = self.peek();
                return Err(format!(
                    "expected newline or ';' after statement at {}:{}, found {:?}",
                    tok.span.line, tok.span.col, tok.kind
                ));
            }
        }
        Ok(Script { stmts })
    }

    fn parse_stmt(&mut self) -> Result<Stmt, String> {
        let span = self.peek().span;
        if matches!(self.peek().kind, TokenKind::Assert) {
            self.advance();
            let cond = self.parse_expr()?;
            let message = if matches!(self.peek().kind, TokenKind::Comma) {
                self.advance();
                self.skip_newlines();
                Some(self.parse_expr()?)
            } else {
                None
            };
            return Ok(Stmt::Assert {
                cond,
                message,
                span,
            });
        }

        // Variable assignment: `ident = expr`
        if let TokenKind::Ident(name) = self.peek().kind.clone() {
            if matches!(self.peek_offset(1).kind, TokenKind::Eq) {
                self.advance(); // ident
                self.advance(); // '='
                self.skip_newlines();
                let expr = self.parse_expr()?;
                return Ok(Stmt::Assign { name, expr, span });
            }
        }

        let expr = self.parse_expr()?;
        Ok(Stmt::Expr { expr, span })
    }

    fn parse_expr(&mut self) -> Result<Expr, String> {
        self.parse_pipe()
    }

    fn parse_pipe(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_or()?;
        while self.next_non_newline_is_pipe() {
            self.skip_newlines();
            let pipe_span = self.advance().span; // consume '|'
            self.skip_newlines();

            let (op_name, _name_span) = match self.peek().kind.clone() {
                TokenKind::Ident(name) => {
                    let s = self.advance().span;
                    (name, s)
                }
                other => {
                    let s = self.peek().span;
                    return Err(format!(
                        "expected pipe operator name after '|' at {}:{}, found {:?}",
                        s.line, s.col, other
                    ));
                }
            };

            let args = if matches!(self.peek().kind, TokenKind::LParen) {
                self.parse_call_args()?
            } else {
                Vec::new()
            };

            lhs = Expr::Pipe {
                lhs: Box::new(lhs),
                op_name,
                args,
                span: pipe_span,
            };
        }
        Ok(lhs)
    }

    fn parse_or(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_and()?;
        while matches!(self.peek().kind, TokenKind::OrOr) {
            let span = self.advance().span;
            let rhs = self.parse_and()?;
            lhs = Expr::Binary {
                op: BinOp::Or,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
                span,
            };
        }
        Ok(lhs)
    }

    fn parse_and(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_equality()?;
        while matches!(self.peek().kind, TokenKind::AndAnd) {
            let span = self.advance().span;
            let rhs = self.parse_equality()?;
            lhs = Expr::Binary {
                op: BinOp::And,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
                span,
            };
        }
        Ok(lhs)
    }

    fn parse_equality(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_comparison()?;
        loop {
            let op = match self.peek().kind {
                TokenKind::EqEq => BinOp::Eq,
                TokenKind::BangEq => BinOp::Ne,
                _ => break,
            };
            let span = self.advance().span;
            let rhs = self.parse_comparison()?;
            lhs = Expr::Binary {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
                span,
            };
        }
        Ok(lhs)
    }

    fn parse_comparison(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_additive()?;
        loop {
            let op = match self.peek().kind {
                TokenKind::Lt => BinOp::Lt,
                TokenKind::LtEq => BinOp::Le,
                TokenKind::Gt => BinOp::Gt,
                TokenKind::GtEq => BinOp::Ge,
                _ => break,
            };
            let span = self.advance().span;
            let rhs = self.parse_additive()?;
            lhs = Expr::Binary {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
                span,
            };
        }
        Ok(lhs)
    }

    fn parse_additive(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_multiplicative()?;
        loop {
            let op = match self.peek().kind {
                TokenKind::Plus => BinOp::Add,
                TokenKind::Minus => BinOp::Sub,
                _ => break,
            };
            let span = self.advance().span;
            let rhs = self.parse_multiplicative()?;
            lhs = Expr::Binary {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
                span,
            };
        }
        Ok(lhs)
    }

    fn parse_multiplicative(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_unary()?;
        loop {
            let op = match self.peek().kind {
                TokenKind::Star => BinOp::Mul,
                TokenKind::Slash => BinOp::Div,
                _ => break,
            };
            let span = self.advance().span;
            let rhs = self.parse_unary()?;
            lhs = Expr::Binary {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
                span,
            };
        }
        Ok(lhs)
    }

    fn parse_unary(&mut self) -> Result<Expr, String> {
        match self.peek().kind {
            TokenKind::Minus => {
                let span = self.advance().span;
                let expr = self.parse_unary()?;
                Ok(Expr::Unary {
                    op: UnaryOp::Neg,
                    expr: Box::new(expr),
                    span,
                })
            }
            TokenKind::Bang => {
                let span = self.advance().span;
                let expr = self.parse_unary()?;
                Ok(Expr::Unary {
                    op: UnaryOp::Not,
                    expr: Box::new(expr),
                    span,
                })
            }
            _ => self.parse_postfix(),
        }
    }

    fn parse_postfix(&mut self) -> Result<Expr, String> {
        let mut expr = self.parse_primary()?;
        while matches!(self.peek().kind, TokenKind::Dot) {
            let dot_span = self.advance().span;
            let field = match self.peek().kind.clone() {
                TokenKind::Ident(f) => {
                    self.advance();
                    f
                }
                other => {
                    let s = self.peek().span;
                    return Err(format!(
                        "expected field name after '.' at {}:{}, found {:?}",
                        s.line, s.col, other
                    ));
                }
            };
            expr = Expr::Member {
                object: Box::new(expr),
                field,
                span: dot_span,
            };
        }
        Ok(expr)
    }

    fn parse_primary(&mut self) -> Result<Expr, String> {
        let tok = self.peek().clone();
        match tok.kind {
            TokenKind::Number(n) => {
                self.advance();
                Ok(Expr::Number(n, tok.span))
            }
            TokenKind::Bool(b) => {
                self.advance();
                Ok(Expr::Bool(b, tok.span))
            }
            TokenKind::Str(s) => {
                self.advance();
                Ok(Expr::Str(s, tok.span))
            }
            TokenKind::Ident(name) => {
                self.advance();
                if matches!(self.peek().kind, TokenKind::LParen) {
                    let args = self.parse_call_args()?;
                    Ok(Expr::Call {
                        name,
                        args,
                        span: tok.span,
                    })
                } else {
                    Ok(Expr::Ident(name, tok.span))
                }
            }
            TokenKind::LParen => {
                self.advance();
                self.skip_newlines();
                if matches!(self.peek().kind, TokenKind::RParen) {
                    self.advance();
                    return Ok(Expr::Tuple(Vec::new(), tok.span));
                }
                let first = self.parse_expr()?;
                self.skip_newlines();
                if matches!(self.peek().kind, TokenKind::Comma) {
                    let mut items = vec![first];
                    while matches!(self.peek().kind, TokenKind::Comma) {
                        self.advance();
                        self.skip_newlines();
                        if matches!(self.peek().kind, TokenKind::RParen) {
                            break;
                        }
                        items.push(self.parse_expr()?);
                        self.skip_newlines();
                    }
                    self.expect(TokenKind::RParen, "')'")?;
                    Ok(Expr::Tuple(items, tok.span))
                } else {
                    self.expect(TokenKind::RParen, "')'")?;
                    Ok(first)
                }
            }
            TokenKind::LBracket => {
                self.advance();
                self.skip_newlines();
                let mut items = Vec::new();
                while !matches!(self.peek().kind, TokenKind::RBracket | TokenKind::Eof) {
                    items.push(self.parse_expr()?);
                    self.skip_newlines();
                    if matches!(self.peek().kind, TokenKind::Comma) {
                        self.advance();
                        self.skip_newlines();
                    } else {
                        break;
                    }
                }
                self.expect(TokenKind::RBracket, "']'")?;
                Ok(Expr::List(items, tok.span))
            }
            other => Err(format!(
                "unexpected token {:?} at {}:{}",
                other, tok.span.line, tok.span.col
            )),
        }
    }

    fn parse_call_args(&mut self) -> Result<Vec<CallArg>, String> {
        self.expect(TokenKind::LParen, "'('")?;
        self.skip_newlines();
        let mut args = Vec::new();
        while !matches!(self.peek().kind, TokenKind::RParen | TokenKind::Eof) {
            let arg_span = self.peek().span;
            let named = if let TokenKind::Ident(k) = self.peek().kind.clone() {
                if matches!(self.peek_offset(1).kind, TokenKind::Eq) {
                    self.advance(); // key
                    self.advance(); // '='
                    self.skip_newlines();
                    Some(k)
                } else {
                    None
                }
            } else {
                None
            };
            let value = self.parse_expr()?;
            args.push(CallArg {
                name: named,
                value,
                span: arg_span,
            });
            self.skip_newlines();
            if matches!(self.peek().kind, TokenKind::Comma) {
                self.advance();
                self.skip_newlines();
            } else {
                break;
            }
        }
        self.expect(TokenKind::RParen, "')'")?;
        Ok(args)
    }
}
