//! Semantic analysis: variable resolution, scope checking, undefined names.

use crate::ast::{AssignTarget, Expr, Program, Statement};
use crate::diagnostics::{Diagnostic, Location};

pub type Result<T> = std::result::Result<T, Vec<Diagnostic>>;

struct Resolver {
    scopes: Vec<Vec<String>>,
    errors: Vec<Diagnostic>,
}

const BUILTINS: &[&str] = &[
    "print", "range", "len", "str", "int", "float", "bool", "open", "abs", "max", "min", "sum",
];

impl Resolver {
    fn new() -> Self {
        Self {
            scopes: vec![Vec::new()],
            errors: Vec::new(),
        }
    }

    fn enter_scope(&mut self) {
        self.scopes.push(Vec::new());
    }

    fn leave_scope(&mut self) {
        self.scopes.pop();
    }

    fn declare(&mut self, name: String) {
        if let Some(top) = self.scopes.last_mut() {
            top.push(name);
        }
    }

    fn resolve(&mut self, name: &str, loc: Location) {
        let found = self
            .scopes
            .iter()
            .rev()
            .any(|s| s.contains(&name.to_string()))
            || BUILTINS.contains(&name);
        if !found {
            self.errors.push(Diagnostic::error(
                format!("Undefined variable '{name}'"),
                loc,
            ));
        }
    }

    fn resolve_expr(&mut self, expr: &Expr) {
        match expr {
            Expr::Var(name) => self.resolve(name, Location::unknown()),
            Expr::BinOp { left, op: _, right } => {
                self.resolve_expr(left);
                self.resolve_expr(right);
            }
            Expr::UnaryOp { operand, .. } => self.resolve_expr(operand),
            Expr::Call { func, args } => {
                self.resolve_expr(func);
                for a in args {
                    self.resolve_expr(a);
                }
            }
            Expr::List(items) => {
                for i in items {
                    self.resolve_expr(i);
                }
            }
            Expr::Dict(pairs) => {
                for (k, v) in pairs {
                    self.resolve_expr(k);
                    self.resolve_expr(v);
                }
            }
            Expr::Set(items) => {
                for i in items {
                    self.resolve_expr(i);
                }
            }
            Expr::Tuple(items) => {
                for i in items {
                    self.resolve_expr(i);
                }
            }
            Expr::Index { obj, index } => {
                self.resolve_expr(obj);
                self.resolve_expr(index);
            }
            Expr::Slice {
                obj,
                start,
                stop,
                step,
            } => {
                self.resolve_expr(obj);
                if let Some(s) = start {
                    self.resolve_expr(s);
                }
                if let Some(s) = stop {
                    self.resolve_expr(s);
                }
                if let Some(s) = step {
                    self.resolve_expr(s);
                }
            }
            Expr::Attribute { obj, .. } => self.resolve_expr(obj),
            Expr::Int(_) | Expr::Decimal(_) | Expr::String(_) | Expr::Bool(_) | Expr::None => {}
        }
    }

    fn resolve_stmt(&mut self, stmt: &Statement) {
        match stmt {
            Statement::Expr(e) => self.resolve_expr(e),
            Statement::Assign { target, value } => {
                self.resolve_expr(value);
                match target {
                    AssignTarget::Var(name) => self.declare(name.clone()),
                    AssignTarget::Index { obj, index } => {
                        self.resolve_expr(obj);
                        self.resolve_expr(index);
                    }
                    AssignTarget::Slice { obj, .. } => {
                        self.resolve_expr(obj);
                    }
                }
            }
            Statement::Print { args } => {
                for a in args {
                    self.resolve_expr(a);
                }
            }
            Statement::If { branches, orelse } => {
                for (cond, body) in branches {
                    self.resolve_expr(cond);
                    for s in body {
                        self.resolve_stmt(s);
                    }
                }
                if let Some(o) = orelse {
                    for s in o {
                        self.resolve_stmt(s);
                    }
                }
            }
            Statement::While { condition, body } => {
                self.resolve_expr(condition);
                for s in body {
                    self.resolve_stmt(s);
                }
            }
            Statement::For {
                target,
                iterable,
                body,
            } => {
                self.resolve_expr(iterable);
                self.declare(target.clone());
                self.enter_scope();
                for s in body {
                    self.resolve_stmt(s);
                }
                self.leave_scope();
            }
            Statement::FuncDef { params, body, .. } => {
                self.enter_scope();
                for p in params {
                    self.declare(p.clone());
                }
                for s in body {
                    self.resolve_stmt(s);
                }
                self.leave_scope();
            }
            Statement::Return { value } => {
                if let Some(v) = value {
                    self.resolve_expr(v);
                }
            }
            Statement::Break | Statement::Continue => {}
            Statement::Global { names } | Statement::Nonlocal { names } => {
                for n in names {
                    self.declare(n.clone());
                }
            }
            Statement::Import { module, alias } => {
                self.declare(alias.clone().unwrap_or(module.clone()));
            }
            Statement::FromImport { module: _, names } => {
                for (name, alias) in names {
                    self.declare(alias.clone().unwrap_or(name.clone()));
                }
            }
            Statement::Try {
                body,
                handlers,
                orelse,
                finally,
            } => {
                for s in body {
                    self.resolve_stmt(s);
                }
                for (_, var, hbody) in handlers {
                    if let Some(v) = var {
                        self.declare(v.clone());
                    }
                    self.enter_scope();
                    for s in hbody {
                        self.resolve_stmt(s);
                    }
                    self.leave_scope();
                }
                if let Some(o) = orelse {
                    for s in o {
                        self.resolve_stmt(s);
                    }
                }
                if let Some(f) = finally {
                    for s in f {
                        self.resolve_stmt(s);
                    }
                }
            }
            Statement::Raise { expr } => {
                if let Some(e) = expr {
                    self.resolve_expr(e);
                }
            }
        }
    }

    pub fn analyze(mut self, program: &Program) -> Result<()> {
        // Pre-declare all function names so forward references resolve
        for stmt in &program.statements {
            if let Statement::FuncDef { name, .. } = stmt {
                self.declare(name.clone());
            }
        }
        for stmt in &program.statements {
            self.resolve_stmt(stmt);
        }
        if self.errors.is_empty() {
            Ok(())
        } else {
            Err(self.errors)
        }
    }
}

/// Entry point for semantic analysis.
pub fn analyze(program: &Program) -> Result<()> {
    Resolver::new().analyze(program)
}
