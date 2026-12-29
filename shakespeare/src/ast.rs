//! Abstract Syntax Tree nodes for Lipogram.

#[derive(Debug, Clone)]
pub struct Program {
    pub statements: Vec<Statement>,
}

#[derive(Debug, Clone)]
pub enum Statement {
    Expr(Expr),
    Assign {
        target: AssignTarget,
        value: Expr,
    },
    Print {
        /// Each argument paired with whether whitespace followed the preceding comma.
        /// The first argument always has `false`.
        args: Vec<(Expr, bool)>,
    },
    If {
        branches: Vec<(Expr, Vec<Statement>)>,
        orelse: Option<Vec<Statement>>,
    },
    While {
        condition: Expr,
        body: Vec<Statement>,
    },
    For {
        target: String,
        iterable: Expr,
        body: Vec<Statement>,
    },
    FuncDef {
        name: String,
        params: Vec<String>,
        defaults: Vec<Option<Expr>>,
        body: Vec<Statement>,
    },
    Return {
        value: Option<Expr>,
    },
    Global {
        names: Vec<String>,
    },
    Nonlocal {
        names: Vec<String>,
    },
    Import {
        module: String,
        alias: Option<String>,
    },
    FromImport {
        module: String,
        names: Vec<(String, Option<String>)>,
    },
    Try {
        body: Vec<Statement>,
        handlers: Vec<(Option<String>, Option<String>, Vec<Statement>)>,
        orelse: Option<Vec<Statement>>,
        finally: Option<Vec<Statement>>,
    },
    Raise {
        expr: Option<Expr>,
    },
    Break,
    Continue,
}

#[derive(Debug, Clone)]
pub enum AssignTarget {
    Var(String),
    Index {
        obj: Box<Expr>,
        index: Box<Expr>,
    },
    Slice {
        obj: Box<Expr>,
        start: Option<Box<Expr>>,
        stop: Option<Box<Expr>>,
        step: Option<Box<Expr>>,
    },
}

#[derive(Debug, Clone)]
pub enum Expr {
    Int(i64),
    Decimal(f64),
    String(String),
    Bool(bool),
    None,
    Var(String),
    List(Vec<Expr>),
    Dict(Vec<(Expr, Expr)>),
    Set(Vec<Expr>),
    Tuple(Vec<Expr>),
    BinOp {
        left: Box<Expr>,
        op: BinOp,
        right: Box<Expr>,
    },
    UnaryOp {
        op: UnaryOp,
        operand: Box<Expr>,
    },
    Call {
        func: Box<Expr>,
        args: Vec<Expr>,
    },
    Index {
        obj: Box<Expr>,
        index: Box<Expr>,
    },
    Slice {
        obj: Box<Expr>,
        start: Option<Box<Expr>>,
        stop: Option<Box<Expr>>,
        step: Option<Box<Expr>>,
    },
    Attribute {
        obj: Box<Expr>,
        name: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Pow,
    Eq,
    Ne,
    Gt,
    Lt,
    Ge,
    Le,
    And,
    Or,
    Is,
    IsNot,
    In,
    NotIn,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    Neg,
    Not,
}
