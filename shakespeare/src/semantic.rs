//! Semantic analysis: variable resolution, scope checking, undefined names.

use crate::ast::{AssignTarget, Expr, Program, Statement};
use crate::diagnostics::{Diagnostic, Location};

pub type Result<T> = std::result::Result<T, Vec<Diagnostic>>;

struct Resolver {
    scopes: Vec<Vec<String>>,
    errors: Vec<Diagnostic>,
    /// Number of enclosing function bodies. Used to reject top-level `return`.
    in_function: usize,
}

const BUILTINS: &[&str] = &[
    "print",
    "input",
    "range",
    "len",
    "string",
    "integer",
    "decimal",
    "bool",
    "open",
    "pow",
    "ValueError",
    "TypeError",
];

impl Resolver {
    fn new() -> Self {
        Self {
            scopes: vec![Vec::new()],
            errors: Vec::new(),
            in_function: 0,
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
                    AssignTarget::Slice {
                        obj,
                        start,
                        stop,
                        step,
                    } => {
                        self.resolve_expr(obj);
                        if let Some(e) = start {
                            self.resolve_expr(e);
                        }
                        if let Some(e) = stop {
                            self.resolve_expr(e);
                        }
                        if let Some(e) = step {
                            self.resolve_expr(e);
                        }
                    }
                }
            }
            Statement::Print { args } => {
                for (a, _) in args {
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
                // Lipogram variables are function-scoped, so a for-loop body
                // does not introduce a new scope.
                for s in body {
                    self.resolve_stmt(s);
                }
            }
            Statement::FuncDef {
                params,
                defaults: _,
                body,
                ..
            } => {
                // Default argument expressions are resolved at call time
                // (in the caller's scope), not at definition time. Do not
                // resolve them here.
                self.enter_scope();
                for p in params {
                    self.declare(p.clone());
                }
                self.in_function += 1;
                for s in body {
                    self.resolve_stmt(s);
                }
                self.in_function -= 1;
                self.leave_scope();
            }
            Statement::Return { value } => {
                if self.in_function == 0 {
                    self.errors.push(Diagnostic::error(
                        "`return` outside of a function".to_string(),
                        Location::unknown(),
                    ));
                }
                if let Some(v) = value {
                    self.resolve_expr(v);
                }
            }
            Statement::Break | Statement::Continue => {}
            Statement::Global { names } => {
                for n in names {
                    self.declare(n.clone());
                }
            }
            Statement::Nonlocal { .. } => {
                self.errors.push(Diagnostic::error(
                    "nonlocal is not supported by the native compiler (nested functions are deferred)".to_string(),
                    Location::unknown(),
                ));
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
                self.errors.push(Diagnostic::error(
                    "try/except/finally is not supported by the native compiler yet".to_string(),
                    Location::unknown(),
                ));
                for s in body {
                    self.resolve_stmt(s);
                }
                for (_, var, hbody) in handlers {
                    if let Some(v) = var {
                        self.declare(v.clone());
                    }
                    for s in hbody {
                        self.resolve_stmt(s);
                    }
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
                self.errors.push(Diagnostic::error(
                    "raise is not supported by the native compiler yet".to_string(),
                    Location::unknown(),
                ));
                if let Some(e) = expr {
                    self.resolve_expr(e);
                }
            }
        }
    }

    pub fn analyze(mut self, program: &Program) -> Result<()> {
        // Lipogram variables are function/module scoped and module-level names
        // are resolved dynamically by the reference environment, so a function
        // body may reference a module variable assigned later. Pre-declare all
        // top-level names (functions, variables, loop targets, imports) before
        // resolving any statement bodies.
        fn collect_top_names(stmts: &[Statement], out: &mut Vec<String>) {
            for stmt in stmts {
                match stmt {
                    Statement::FuncDef { name, .. } => out.push(name.clone()),
                    Statement::Assign {
                        target: AssignTarget::Var(name),
                        ..
                    } => out.push(name.clone()),
                    Statement::For { target, body, .. } => {
                        out.push(target.clone());
                        collect_top_names(body, out);
                    }
                    Statement::If { branches, orelse } => {
                        for (_, body) in branches {
                            collect_top_names(body, out);
                        }
                        if let Some(body) = orelse {
                            collect_top_names(body, out);
                        }
                    }
                    Statement::While { body, .. } => collect_top_names(body, out),
                    Statement::Import { module, alias } => {
                        out.push(alias.clone().unwrap_or_else(|| module.clone()));
                    }
                    Statement::FromImport { names, .. } => {
                        for (name, alias) in names {
                            out.push(alias.clone().unwrap_or_else(|| name.clone()));
                        }
                    }
                    Statement::Global { names } => out.extend(names.iter().cloned()),
                    Statement::Try {
                        body,
                        handlers,
                        orelse,
                        finally,
                    } => {
                        collect_top_names(body, out);
                        for (_, var, b) in handlers {
                            if let Some(v) = var {
                                out.push(v.clone());
                            }
                            collect_top_names(b, out);
                        }
                        if let Some(b) = orelse {
                            collect_top_names(b, out);
                        }
                        if let Some(b) = finally {
                            collect_top_names(b, out);
                        }
                    }
                    _ => {}
                }
            }
        }
        let mut top_names = Vec::new();
        collect_top_names(&program.statements, &mut top_names);
        for name in top_names {
            self.declare(name);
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
