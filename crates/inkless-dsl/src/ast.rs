//! Abstract syntax tree for the `inkless-dsl` vector authoring and DOM-mutation language.

/// Source location for diagnostics.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Span {
    pub line: usize,
    pub col: usize,
}

/// A parsed DSL script consisting of ordered statements.
#[derive(Clone, Debug, PartialEq)]
pub struct Script {
    pub stmts: Vec<Stmt>,
}

/// Top-level statement in `inkless-dsl`.
#[derive(Clone, Debug, PartialEq)]
pub enum Stmt {
    /// Variable binding (`name = expr`).
    Assign {
        name: String,
        expr: Expr,
        span: Span,
    },
    /// Spatial/invariant assertion (`assert cond [, "msg"]`).
    Assert {
        cond: Expr,
        message: Option<Expr>,
        span: Span,
    },
    /// Bare expression statement (e.g. `canvas(...)`, `rect(...) | fill(...)`).
    Expr { expr: Expr, span: Span },
}

/// Positional or named function/operator call argument.
#[derive(Clone, Debug, PartialEq)]
pub struct CallArg {
    pub name: Option<String>,
    pub value: Expr,
    pub span: Span,
}

/// Binary operators ordered by standard precedence.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
}

impl BinOp {
    pub fn as_str(&self) -> &'static str {
        match self {
            BinOp::Add => "+",
            BinOp::Sub => "-",
            BinOp::Mul => "*",
            BinOp::Div => "/",
            BinOp::Eq => "==",
            BinOp::Ne => "!=",
            BinOp::Lt => "<",
            BinOp::Le => "<=",
            BinOp::Gt => ">",
            BinOp::Ge => ">=",
            BinOp::And => "&&",
            BinOp::Or => "||",
        }
    }
}

/// Unary prefix operators.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum UnaryOp {
    Neg,
    Not,
}

/// Expressions in `inkless-dsl`.
#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    Number(f64, Span),
    Bool(bool, Span),
    Str(String, Span),
    Ident(String, Span),
    List(Vec<Expr>, Span),
    Tuple(Vec<Expr>, Span),
    Unary {
        op: UnaryOp,
        expr: Box<Expr>,
        span: Span,
    },
    Binary {
        op: BinOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
        span: Span,
    },
    Member {
        object: Box<Expr>,
        field: String,
        span: Span,
    },
    Call {
        name: String,
        args: Vec<CallArg>,
        span: Span,
    },
    Pipe {
        lhs: Box<Expr>,
        op_name: String,
        args: Vec<CallArg>,
        span: Span,
    },
}

impl Expr {
    pub fn span(&self) -> Span {
        match self {
            Expr::Number(_, s)
            | Expr::Bool(_, s)
            | Expr::Str(_, s)
            | Expr::Ident(_, s)
            | Expr::List(_, s)
            | Expr::Tuple(_, s)
            | Expr::Unary { span: s, .. }
            | Expr::Binary { span: s, .. }
            | Expr::Member { span: s, .. }
            | Expr::Call { span: s, .. }
            | Expr::Pipe { span: s, .. } => *s,
        }
    }
}
