//! Module resolution and loading for Lipogram `.lipo` modules.
//!
//! Modules are loaded at compile time and flattened into the single native
//! translation unit produced by the code generator. Each module gets a unique
//! prefix for its top-level globals and functions so names from different
//! modules cannot collide. Imports are cached (each module body executes once,
//! at its first import point) and circular imports are tolerated: a module
//! already being loaded is not flattened a second time, so references through
//! its namespace resolve to the shared globals that exist in the final program.

use crate::ast::{AssignTarget, Expr, Program, Statement};
use crate::diagnostics::{Diagnostic, Location};
use crate::lexer::Lexer;
use crate::parser::Parser;
use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn error<T>(msg: impl Into<String>) -> Result<T, Diagnostic> {
    Err(Diagnostic::error(msg.into(), Location::unknown()))
}

#[derive(Clone)]
struct Ctx {
    globals: HashMap<String, String>,
    ns_bindings: HashMap<String, PathBuf>,
    base_dir: PathBuf,
}

struct ModuleEntry {
    ast: Option<Program>,
    globals: HashMap<String, String>,
    function_names: HashSet<String>,
    ns_bindings: HashMap<String, PathBuf>,
    transforming: bool,
    done: bool,
    flattened: Vec<Statement>,
}

struct FuncScope {
    locals: HashSet<String>,
    globals: HashSet<String>,
}

struct FuncTemplate {
    params: Vec<String>,
    defaults: Vec<Option<Expr>>,
    body: Vec<Statement>,
}

pub struct ModuleResolver {
    modules: HashMap<PathBuf, ModuleEntry>,
    emitted: HashSet<PathBuf>,
    next_id: usize,
}

impl ModuleResolver {
    pub fn new() -> Self {
        Self {
            modules: HashMap::new(),
            emitted: HashSet::new(),
            next_id: 0,
        }
    }

    /// Resolve all imports in an entry program. `base_dir` is the directory
    /// containing the entry source file; module files are searched relative to
    /// the importing module first, then `LIPOGRAM_PATH` directories.
    pub fn resolve_entry(program: Program, base_dir: &Path) -> Result<Program, Diagnostic> {
        let mut resolver = ModuleResolver::new();
        resolver.resolve_main(program, base_dir)
    }

    fn resolve_main(&mut self, program: Program, base_dir: &Path) -> Result<Program, Diagnostic> {
        let mut global_names = HashSet::new();
        collect_module_globals(&program.statements, &mut global_names);
        let mut globals = HashMap::new();
        for name in &global_names {
            globals.insert(name.clone(), name.clone());
        }

        // Pre-resolve all direct top-level imports so function bodies defined
        // before an import statement can still resolve module attributes.
        let mut ns_bindings = HashMap::new();
        let (imports, from_imports) = scan_direct_imports(&program.statements);
        for (module, alias) in &imports {
            let target = resolve_module(module, base_dir)?;
            self.ensure_module(&target)?;
            ns_bindings.insert(alias.clone().unwrap_or_else(|| module.clone()), target);
        }
        for module in &from_imports {
            let target = resolve_module(module, base_dir)?;
            self.ensure_module(&target)?;
        }

        let ctx = Ctx {
            globals,
            ns_bindings,
            base_dir: base_dir.to_path_buf(),
        };
        let mut out = Vec::new();
        for stmt in program.statements {
            self.transform_top_stmt(stmt, &ctx, &mut out)?;
        }
        Ok(Program { statements: out })
    }

    fn ensure_module(&mut self, path: &Path) -> Result<(), Diagnostic> {
        let path = canonical(path);
        if self.modules.contains_key(&path) {
            return Ok(());
        }
        let src = fs::read_to_string(&path).map_err(|e| {
            Diagnostic::error(
                format!("cannot read module '{}': {e}", path.display()),
                Location::unknown(),
            )
        })?;
        let mut lexer = Lexer::new(&src);
        let tokens = lexer.tokenize().map_err(|d| {
            Diagnostic::error(
                format!("in module '{}': {}", path.display(), d.message),
                d.location,
            )
        })?;
        let parser = Parser::new(tokens);
        let program = parser.parse().map_err(|d| {
            Diagnostic::error(
                format!("in module '{}': {}", path.display(), d.message),
                d.location,
            )
        })?;

        let id = self.next_id;
        self.next_id += 1;
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("module");
        let clean_stem: String = stem
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let prefix = format!("__lipomod{id}_{clean_stem}_");

        let mut names = HashSet::new();
        collect_module_globals(&program.statements, &mut names);
        let mut function_names = HashSet::new();
        for stmt in &program.statements {
            if let Statement::FuncDef { name, .. } = stmt {
                function_names.insert(name.clone());
            }
        }
        let mut sorted: Vec<String> = names.into_iter().collect();
        sorted.sort();
        let mut globals = HashMap::new();
        for name in sorted {
            globals.insert(name.clone(), format!("{prefix}{name}"));
        }

        let dir = path
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| PathBuf::from("."));

        // Collect import targets before inserting so metadata can be resolved
        // after the entry exists (breaking circular metadata recursion).
        let (imports, from_imports) = scan_direct_imports(&program.statements);
        let mut pending = Vec::new();
        for (module, alias) in imports {
            let target = resolve_module(&module, &dir)?;
            pending.push((Some(alias.unwrap_or(module)), target));
        }
        for module in from_imports {
            let target = resolve_module(&module, &dir)?;
            pending.push((None, target));
        }

        self.modules.insert(
            path.clone(),
            ModuleEntry {
                ast: Some(program),
                globals,
                function_names,
                ns_bindings: HashMap::new(),
                transforming: false,
                done: false,
                flattened: Vec::new(),
            },
        );

        for (alias, target) in pending {
            self.ensure_module(&target)?;
            if let Some(alias) = alias {
                if let Some(entry) = self.modules.get_mut(&path) {
                    entry.ns_bindings.insert(alias, target);
                }
            }
        }
        Ok(())
    }

    fn transform_module(&mut self, path: &Path) -> Result<Vec<Statement>, Diagnostic> {
        let path = canonical(path);
        self.ensure_module(&path)?;
        {
            let entry = self.modules.get(&path).unwrap();
            if entry.done {
                return Ok(entry.flattened.clone());
            }
            if entry.transforming {
                // Circular import: the module body is already being emitted by
                // an ancestor; do not emit it twice.
                return Ok(Vec::new());
            }
        }
        {
            let entry = self.modules.get_mut(&path).unwrap();
            entry.transforming = true;
        }
        let program = self
            .modules
            .get_mut(&path)
            .unwrap()
            .ast
            .take()
            .ok_or_else(|| {
                Diagnostic::error(
                    format!("module '{}' was already consumed", path.display()),
                    Location::unknown(),
                )
            })?;
        let entry = self.modules.get(&path).unwrap();
        let ns_bindings = entry.ns_bindings.clone();
        let globals = entry.globals.clone();
        let base_dir = path
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| PathBuf::from("."));
        let ctx = Ctx {
            globals,
            ns_bindings,
            base_dir,
        };

        let mut out = Vec::new();
        for stmt in program.statements {
            self.transform_top_stmt(stmt, &ctx, &mut out)?;
        }
        {
            let entry = self.modules.get_mut(&path).unwrap();
            entry.transforming = false;
            entry.done = true;
            entry.ast = None;
            entry.flattened = out.clone();
        }
        Ok(out)
    }

    /// Return the flattened statements of a module the first time it is
    /// imported; subsequent imports reuse the cached module state.
    fn flattened_unique(&mut self, path: &Path) -> Result<Vec<Statement>, Diagnostic> {
        let path = canonical(path);
        self.ensure_module(&path)?;
        if self.emitted.contains(&path) {
            return Ok(Vec::new());
        }
        if self
            .modules
            .get(&path)
            .map(|e| e.transforming)
            .unwrap_or(false)
        {
            return Ok(Vec::new());
        }
        let stmts = self.transform_module(&path)?;
        if self.emitted.insert(path) {
            Ok(stmts)
        } else {
            Ok(Vec::new())
        }
    }

    fn transform_top_stmt(
        &mut self,
        stmt: Statement,
        ctx: &Ctx,
        out: &mut Vec<Statement>,
    ) -> Result<(), Diagnostic> {
        match stmt {
            Statement::Import { module, alias } => {
                let bound = alias.clone().unwrap_or_else(|| module.clone());
                let target = if let Some(path) = ctx.ns_bindings.get(&bound) {
                    path.clone()
                } else {
                    resolve_module(&module, &ctx.base_dir)?
                };
                let flattened = self.flattened_unique(&target)?;
                out.extend(flattened);
                Ok(())
            }
            Statement::FromImport { module, names } => {
                let target = resolve_module(&module, &ctx.base_dir)?;
                self.ensure_module(&target)?;
                let flattened = self.flattened_unique(&target)?;
                out.extend(flattened);
                for (name, alias) in names {
                    let (export_sym, is_function, flattened_func) = {
                        let entry = self.modules.get(&target).ok_or_else(|| {
                            Diagnostic::error(
                                format!("Module '{module}' was not loaded"),
                                Location::unknown(),
                            )
                        })?;
                        let export_sym = entry.globals.get(&name).cloned().ok_or_else(|| {
                            Diagnostic::error(
                                format!("Module '{module}' has no attribute '{name}'"),
                                Location::unknown(),
                            )
                        })?;
                        let is_function = entry.function_names.contains(&name);
                        let flattened_func = if is_function {
                            entry.flattened.iter().find_map(|stmt| match stmt {
                                Statement::FuncDef {
                                    name: fname,
                                    params,
                                    defaults,
                                    body,
                                } if fname == &export_sym => Some(FuncTemplate {
                                    params: params.clone(),
                                    defaults: defaults.clone(),
                                    body: body.clone(),
                                }),
                                _ => None,
                            })
                        } else {
                            None
                        };
                        (export_sym, is_function, flattened_func)
                    };
                    let local_name = alias.unwrap_or_else(|| name.clone());
                    let target_sym = ctx.globals.get(&local_name).cloned().unwrap_or(local_name);
                    if is_function {
                        let template = flattened_func.ok_or_else(|| {
                            Diagnostic::error(
                                format!(
                                    "cannot resolve imported function '{name}' from module '{module}' (circular import?)"
                                ),
                                Location::unknown(),
                            )
                        })?;
                        // Emit a local wrapper definition so the imported
                        // function is callable under its imported name while
                        // retaining the module's default expressions and body.
                        out.push(Statement::FuncDef {
                            name: target_sym,
                            params: template.params,
                            defaults: template.defaults,
                            body: template.body,
                        });
                    } else {
                        out.push(Statement::Assign {
                            target: AssignTarget::Var(target_sym),
                            value: Expr::Var(export_sym),
                        });
                    }
                }
                Ok(())
            }
            other => self.transform_stmt(other, ctx, None, out),
        }
    }

    fn map_var(&self, ctx: &Ctx, fscope: Option<&FuncScope>, name: &str) -> String {
        if let Some(scope) = fscope {
            if scope.globals.contains(name) {
                return ctx
                    .globals
                    .get(name)
                    .cloned()
                    .unwrap_or_else(|| name.to_string());
            }
            if scope.locals.contains(name) {
                return name.to_string();
            }
        }
        ctx.globals
            .get(name)
            .cloned()
            .unwrap_or_else(|| name.to_string())
    }

    fn map_global_name(&self, ctx: &Ctx, name: &str) -> String {
        ctx.globals
            .get(name)
            .cloned()
            .unwrap_or_else(|| name.to_string())
    }

    fn namespace_export(
        &self,
        ctx: &Ctx,
        fscope: Option<&FuncScope>,
        alias: &str,
        attr: &str,
    ) -> Result<Option<String>, Diagnostic> {
        if let Some(scope) = fscope {
            if scope.locals.contains(alias) && !scope.globals.contains(alias) {
                return Ok(None);
            }
        }
        if let Some(target) = ctx.ns_bindings.get(alias) {
            if let Some(entry) = self.modules.get(target) {
                if let Some(sym) = entry.globals.get(attr) {
                    return Ok(Some(sym.clone()));
                }
                return error(format!("Module '{alias}' has no attribute '{attr}'"));
            }
        }
        Ok(None)
    }

    fn transform_stmt(
        &self,
        stmt: Statement,
        ctx: &Ctx,
        fscope: Option<&FuncScope>,
        out: &mut Vec<Statement>,
    ) -> Result<(), Diagnostic> {
        match stmt {
            Statement::Expr(e) => {
                out.push(Statement::Expr(self.transform_expr(e, ctx, fscope)?));
            }
            Statement::Assign { target, value } => {
                let value = self.transform_expr(value, ctx, fscope)?;
                let target = match target {
                    AssignTarget::Var(name) => AssignTarget::Var(self.map_var(ctx, fscope, &name)),
                    AssignTarget::Index { obj, index } => AssignTarget::Index {
                        obj: Box::new(self.transform_expr(*obj, ctx, fscope)?),
                        index: Box::new(self.transform_expr(*index, ctx, fscope)?),
                    },
                    AssignTarget::Slice {
                        obj,
                        start,
                        stop,
                        step,
                    } => AssignTarget::Slice {
                        obj: Box::new(self.transform_expr(*obj, ctx, fscope)?),
                        start: match start {
                            Some(s) => Some(Box::new(self.transform_expr(*s, ctx, fscope)?)),
                            None => None,
                        },
                        stop: match stop {
                            Some(s) => Some(Box::new(self.transform_expr(*s, ctx, fscope)?)),
                            None => None,
                        },
                        step: match step {
                            Some(s) => Some(Box::new(self.transform_expr(*s, ctx, fscope)?)),
                            None => None,
                        },
                    },
                };
                out.push(Statement::Assign { target, value });
            }
            Statement::Print { args } => {
                let mut new_args = Vec::with_capacity(args.len());
                for (e, ws) in args {
                    new_args.push((self.transform_expr(e, ctx, fscope)?, ws));
                }
                out.push(Statement::Print { args: new_args });
            }
            Statement::If { branches, orelse } => {
                let mut new_branches = Vec::new();
                for (cond, body) in branches {
                    let cond = self.transform_expr(cond, ctx, fscope)?;
                    let body = self.transform_block(body, ctx, fscope)?;
                    new_branches.push((cond, body));
                }
                let orelse = match orelse {
                    Some(body) => Some(self.transform_block(body, ctx, fscope)?),
                    None => None,
                };
                out.push(Statement::If {
                    branches: new_branches,
                    orelse,
                });
            }
            Statement::While { condition, body } => {
                let condition = self.transform_expr(condition, ctx, fscope)?;
                let body = self.transform_block(body, ctx, fscope)?;
                out.push(Statement::While { condition, body });
            }
            Statement::For {
                target,
                iterable,
                body,
            } => {
                let target = self.map_var(ctx, fscope, &target);
                let iterable = self.transform_expr(iterable, ctx, fscope)?;
                let body = self.transform_block(body, ctx, fscope)?;
                out.push(Statement::For {
                    target,
                    iterable,
                    body,
                });
            }
            Statement::FuncDef {
                name,
                params,
                defaults,
                body,
            } => {
                if fscope.is_some() {
                    return error(
                        "nested function definitions are not supported by the native compiler",
                    );
                }
                let mut new_defaults = Vec::with_capacity(defaults.len());
                for d in defaults {
                    new_defaults.push(match d {
                        Some(e) => Some(self.transform_expr(e, ctx, None)?),
                        None => None,
                    });
                }
                let mut global_decls = HashSet::new();
                collect_global_decls(&body, &mut global_decls);
                let mut locals = HashSet::new();
                for p in &params {
                    if !global_decls.contains(p) {
                        locals.insert(p.clone());
                    }
                }
                collect_local_names(&body, &mut locals, &global_decls);
                let body_scope = FuncScope {
                    locals,
                    globals: global_decls,
                };
                let body = self.transform_block(body, ctx, Some(&body_scope))?;
                out.push(Statement::FuncDef {
                    name: self.map_global_name(ctx, &name),
                    params,
                    defaults: new_defaults,
                    body,
                });
            }
            Statement::Return { value } => {
                let value = match value {
                    Some(e) => Some(self.transform_expr(e, ctx, fscope)?),
                    None => None,
                };
                out.push(Statement::Return { value });
            }
            Statement::Global { names } => {
                // `global` declarations refer to module globals; rename them
                // consistently so both codegen's global tracking and emitted
                // assignments see the same symbol.
                let names = names
                    .into_iter()
                    .map(|n| self.map_global_name(ctx, &n))
                    .collect();
                out.push(Statement::Global { names });
            }
            Statement::Nonlocal { .. } => {
                return error("nonlocal is not supported by the native compiler (nested functions are deferred)");
            }
            Statement::Import { .. } | Statement::FromImport { .. } => {
                return error("import statements are only supported at top level");
            }
            Statement::Try { .. } => {
                return error("try/except/finally is not supported by the native compiler yet");
            }
            Statement::Raise { .. } => {
                return error("raise is not supported by the native compiler yet");
            }
            Statement::Break => out.push(Statement::Break),
            Statement::Continue => out.push(Statement::Continue),
        }
        Ok(())
    }

    fn transform_block(
        &self,
        stmts: Vec<Statement>,
        ctx: &Ctx,
        fscope: Option<&FuncScope>,
    ) -> Result<Vec<Statement>, Diagnostic> {
        let mut out = Vec::with_capacity(stmts.len());
        for s in stmts {
            self.transform_stmt(s, ctx, fscope, &mut out)?;
        }
        Ok(out)
    }

    fn transform_expr(
        &self,
        expr: Expr,
        ctx: &Ctx,
        fscope: Option<&FuncScope>,
    ) -> Result<Expr, Diagnostic> {
        Ok(match expr {
            Expr::Int(v) => Expr::Int(v),
            Expr::Decimal(v) => Expr::Decimal(v),
            Expr::String(v) => Expr::String(v),
            Expr::Bool(v) => Expr::Bool(v),
            Expr::None => Expr::None,
            Expr::Var(name) => Expr::Var(self.map_var(ctx, fscope, &name)),
            Expr::BinOp { left, op, right } => Expr::BinOp {
                left: Box::new(self.transform_expr(*left, ctx, fscope)?),
                op,
                right: Box::new(self.transform_expr(*right, ctx, fscope)?),
            },
            Expr::UnaryOp { op, operand } => Expr::UnaryOp {
                op,
                operand: Box::new(self.transform_expr(*operand, ctx, fscope)?),
            },
            Expr::Call { func, args } => {
                if let Expr::Attribute { obj, name } = &*func {
                    if let Expr::Var(alias) = &**obj {
                        if let Some(sym) = self.namespace_export(ctx, fscope, alias, name)? {
                            let mut new_args = Vec::with_capacity(args.len());
                            for a in args {
                                new_args.push(self.transform_expr(a, ctx, fscope)?);
                            }
                            return Ok(Expr::Call {
                                func: Box::new(Expr::Var(sym)),
                                args: new_args,
                            });
                        }
                    }
                }
                let func = self.transform_expr(*func, ctx, fscope)?;
                let mut new_args = Vec::with_capacity(args.len());
                for a in args {
                    new_args.push(self.transform_expr(a, ctx, fscope)?);
                }
                Expr::Call {
                    func: Box::new(func),
                    args: new_args,
                }
            }
            Expr::Index { obj, index } => Expr::Index {
                obj: Box::new(self.transform_expr(*obj, ctx, fscope)?),
                index: Box::new(self.transform_expr(*index, ctx, fscope)?),
            },
            Expr::Slice {
                obj,
                start,
                stop,
                step,
            } => Expr::Slice {
                obj: Box::new(self.transform_expr(*obj, ctx, fscope)?),
                start: match start {
                    Some(s) => Some(Box::new(self.transform_expr(*s, ctx, fscope)?)),
                    None => None,
                },
                stop: match stop {
                    Some(s) => Some(Box::new(self.transform_expr(*s, ctx, fscope)?)),
                    None => None,
                },
                step: match step {
                    Some(s) => Some(Box::new(self.transform_expr(*s, ctx, fscope)?)),
                    None => None,
                },
            },
            Expr::Attribute { obj, name } => {
                if let Expr::Var(alias) = &*obj {
                    if let Some(sym) = self.namespace_export(ctx, fscope, alias, &name)? {
                        return Ok(Expr::Var(sym));
                    }
                }
                let obj = self.transform_expr(*obj, ctx, fscope)?;
                Expr::Attribute {
                    obj: Box::new(obj),
                    name,
                }
            }
            Expr::List(items) => {
                let mut out = Vec::with_capacity(items.len());
                for i in items {
                    out.push(self.transform_expr(i, ctx, fscope)?);
                }
                Expr::List(out)
            }
            Expr::Dict(pairs) => {
                let mut out = Vec::with_capacity(pairs.len());
                for (k, v) in pairs {
                    out.push((
                        self.transform_expr(k, ctx, fscope)?,
                        self.transform_expr(v, ctx, fscope)?,
                    ));
                }
                Expr::Dict(out)
            }
            Expr::Set(items) => {
                let mut out = Vec::with_capacity(items.len());
                for i in items {
                    out.push(self.transform_expr(i, ctx, fscope)?);
                }
                Expr::Set(out)
            }
            Expr::Tuple(items) => {
                let mut out = Vec::with_capacity(items.len());
                for i in items {
                    out.push(self.transform_expr(i, ctx, fscope)?);
                }
                Expr::Tuple(out)
            }
        })
    }
}

fn canonical(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn resolve_module(name: &str, current_dir: &Path) -> Result<PathBuf, Diagnostic> {
    let mut candidates = vec![
        current_dir.join(format!("{name}.lipo")),
        current_dir.join(name).join("__init__.lipo"),
    ];
    if let Ok(paths) = env::var("LIPOGRAM_PATH") {
        for dir in env::split_paths(&paths) {
            candidates.push(dir.join(format!("{name}.lipo")));
            candidates.push(dir.join(name).join("__init__.lipo"));
        }
    }
    for candidate in &candidates {
        if candidate.is_file() {
            return Ok(canonical(candidate));
        }
    }
    error(format!("Module not found: {name}"))
}

fn scan_direct_imports(stmts: &[Statement]) -> (Vec<(String, Option<String>)>, Vec<String>) {
    let mut imports = Vec::new();
    let mut from_imports = Vec::new();
    for stmt in stmts {
        match stmt {
            Statement::Import { module, alias } => {
                imports.push((module.clone(), alias.clone()));
            }
            Statement::FromImport { module, .. } => {
                from_imports.push(module.clone());
            }
            _ => {}
        }
    }
    (imports, from_imports)
}

fn collect_module_globals(stmts: &[Statement], out: &mut HashSet<String>) {
    fn walk(stmt: &Statement, out: &mut HashSet<String>, top_level: bool) {
        match stmt {
            Statement::Assign {
                target: AssignTarget::Var(name),
                ..
            } => {
                if top_level {
                    out.insert(name.clone());
                }
            }
            Statement::Assign {
                target: AssignTarget::Index { .. } | AssignTarget::Slice { .. },
                ..
            } => {}
            Statement::For { target, body, .. } => {
                if top_level {
                    out.insert(target.clone());
                }
                for s in body {
                    walk(s, out, top_level);
                }
            }
            Statement::If { branches, orelse } => {
                for (_, body) in branches {
                    for s in body {
                        walk(s, out, top_level);
                    }
                }
                if let Some(body) = orelse {
                    for s in body {
                        walk(s, out, top_level);
                    }
                }
            }
            Statement::While { body, .. } => {
                for s in body {
                    walk(s, out, top_level);
                }
            }
            Statement::FuncDef { name, body, .. } => {
                if top_level {
                    out.insert(name.clone());
                }
                // `global` declarations inside functions name module globals.
                let mut globals = HashSet::new();
                collect_global_decls(body, &mut globals);
                out.extend(globals);
            }
            Statement::Global { names } => {
                out.extend(names.iter().cloned());
            }
            Statement::FromImport { names, .. } => {
                if top_level {
                    for (name, alias) in names {
                        out.insert(alias.clone().unwrap_or_else(|| name.clone()));
                    }
                }
            }
            Statement::Try {
                body,
                handlers,
                orelse,
                finally,
            } => {
                for s in body {
                    walk(s, out, top_level);
                }
                for (_, var, b) in handlers {
                    if top_level {
                        if let Some(v) = var {
                            out.insert(v.clone());
                        }
                    }
                    for s in b {
                        walk(s, out, top_level);
                    }
                }
                if let Some(b) = orelse {
                    for s in b {
                        walk(s, out, top_level);
                    }
                }
                if let Some(b) = finally {
                    for s in b {
                        walk(s, out, top_level);
                    }
                }
            }
            _ => {}
        }
    }
    for s in stmts {
        walk(s, out, true);
    }
}

fn collect_global_decls(stmts: &[Statement], out: &mut HashSet<String>) {
    for stmt in stmts {
        match stmt {
            Statement::Global { names } => {
                out.extend(names.iter().cloned());
            }
            Statement::If { branches, orelse } => {
                for (_, body) in branches {
                    collect_global_decls(body, out);
                }
                if let Some(body) = orelse {
                    collect_global_decls(body, out);
                }
            }
            Statement::While { body, .. } | Statement::For { body, .. } => {
                collect_global_decls(body, out);
            }
            Statement::Try {
                body,
                handlers,
                orelse,
                finally,
            } => {
                collect_global_decls(body, out);
                for (_, _, b) in handlers {
                    collect_global_decls(b, out);
                }
                if let Some(b) = orelse {
                    collect_global_decls(b, out);
                }
                if let Some(b) = finally {
                    collect_global_decls(b, out);
                }
            }
            _ => {}
        }
    }
}

fn collect_local_names(
    stmts: &[Statement],
    out: &mut HashSet<String>,
    global_decls: &HashSet<String>,
) {
    for stmt in stmts {
        match stmt {
            Statement::Assign {
                target: AssignTarget::Var(name),
                ..
            } => {
                if !global_decls.contains(name) {
                    out.insert(name.clone());
                }
            }
            Statement::For { target, body, .. } => {
                if !global_decls.contains(target) {
                    out.insert(target.clone());
                }
                collect_local_names(body, out, global_decls);
            }
            Statement::If { branches, orelse } => {
                for (_, body) in branches {
                    collect_local_names(body, out, global_decls);
                }
                if let Some(body) = orelse {
                    collect_local_names(body, out, global_decls);
                }
            }
            Statement::While { body, .. } => {
                collect_local_names(body, out, global_decls);
            }
            Statement::Try {
                body,
                handlers,
                orelse,
                finally,
            } => {
                collect_local_names(body, out, global_decls);
                for (_, var, b) in handlers {
                    if let Some(v) = var {
                        if !global_decls.contains(v) {
                            out.insert(v.clone());
                        }
                    }
                    collect_local_names(b, out, global_decls);
                }
                if let Some(b) = orelse {
                    collect_local_names(b, out, global_decls);
                }
                if let Some(b) = finally {
                    collect_local_names(b, out, global_decls);
                }
            }
            _ => {}
        }
    }
}

/// Backwards-compatible stub type retained for the original module API.
pub struct ModuleLoader;

impl ModuleLoader {
    pub fn new() -> Self {
        Self
    }

    pub fn load(&self, _name: &str) -> Result<(), Diagnostic> {
        error("use ModuleResolver::resolve_entry to load Lipogram modules")
    }

    pub fn resolve_program(program: Program, base_dir: &Path) -> Result<Program, Diagnostic> {
        ModuleResolver::resolve_entry(program, base_dir)
    }
}

pub type Result<T, E = Diagnostic> = std::result::Result<T, E>;
