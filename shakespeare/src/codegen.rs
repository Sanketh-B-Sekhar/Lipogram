//! LLVM code generation for Lipogram.
//!
//! Generates textual LLVM IR which is assembled with `llc` and linked against
//! the runtime (`runtime.rs`).
//!
//! Value representation
//! --------------------
//! `%Value = type { i8 tag, i64 payload }`. Every `%Value` owned by generated
//! code carries one reference to its heap payload when the tag denotes a heap
//! object. Copies are retained with `lip_retain_from_struct`; destroyed values
//! are released with `lip_release_from_struct`. Scalars and static string
//! literals make those calls no-ops at runtime.
//!
//! Variable ownership
//! ------------------
//! Each variable slot (local alloca or module global) owns one reference.
//! Loading a variable produces an owned temporary (retained); assigning to a
//! variable transfers the RHS reference into the slot after releasing the old
//! value. Function arguments transfer ownership from caller to callee; callees
//! release all local/parameter slots before returning. A returned value is an
//! owned temporary, retained independently of any local slot.

use crate::ast::{AssignTarget, BinOp, Expr, Program, Statement, UnaryOp};
use crate::diagnostics::{Diagnostic, Location};
use std::collections::{HashMap, HashSet};
use std::fmt::Write;

pub type CodegenResult<T> = std::result::Result<T, Diagnostic>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LipType {
    Int,
    Decimal,
    Bool,
    None,
    String,
    Unknown,
}

impl LipType {
    fn merge_with(self, other: LipType) -> LipType {
        if self == other {
            self
        } else {
            LipType::Unknown
        }
    }
}

const VALUE_TYPE_DEF: &str = "%Value = type { i8, i64 }";

const RUNTIME_DECLS: &[&str] = &[
    "declare i8* @lip_value_from_struct(i8, i64)",
    "declare i8 @lip_value_extract_tag(i8*)",
    "declare i64 @lip_value_extract_payload(i8*)",
    "declare void @lip_release(i8*)",
    "declare void @lip_retain_from_struct(i8, i64)",
    "declare void @lip_release_from_struct(i8, i64, i32)",
    "declare void @lip_print(i8*)",
    "declare void @lip_unset_fail() noreturn",
    "declare void @lip_println()",
    "declare void @lip_print_space()",
    "declare i32 @lip_is_truthy(i8*)",
    "declare i8* @lip_add(i8*, i8*)",
    "declare i8* @lip_sub(i8*, i8*)",
    "declare i8* @lip_mul(i8*, i8*)",
    "declare i8* @lip_div(i8*, i8*)",
    "declare i8* @lip_mod(i8*, i8*)",
    "declare i8* @lip_pow(i8*, i8*)",
    "declare i8* @lip_eq(i8*, i8*)",
    "declare i8* @lip_ne(i8*, i8*)",
    "declare i8* @lip_lt(i8*, i8*)",
    "declare i8* @lip_le(i8*, i8*)",
    "declare i8* @lip_gt(i8*, i8*)",
    "declare i8* @lip_ge(i8*, i8*)",
    "declare i8* @lip_and(i8*, i8*)",
    "declare i8* @lip_or(i8*, i8*)",
    "declare i8* @lip_not(i8*)",
    "declare i8* @lip_neg(i8*)",
    "declare i8* @lip_is(i8*, i8*)",
    "declare i8* @lip_is_not(i8*, i8*)",
    "declare i8* @lip_in(i8*, i8*)",
    "declare i8* @lip_not_in(i8*, i8*)",
    "declare i8* @lip_len(i8*)",
    "declare i8* @lip_string(i8*)",
    "declare i8* @lip_integer(i8*)",
    "declare i8* @lip_decimal(i8*)",
    "declare i8* @lip_bool(i8*)",
    "declare i8* @lip_list_create(i32, i8**)",
    "declare i8* @lip_dict_create(i32, i8**)",
    "declare i8* @lip_set_create(i32, i8**)",
    "declare i8* @lip_tuple_create(i32, i8**)",
    "declare i8* @lip_index(i8*, i8*)",
    "declare i8* @lip_slice(i8*, i8*, i8*, i8*)",
    "declare i8* @lip_set_index(i8*, i8*, i8*)",
    "declare i8* @lip_set_slice(i8*, i8*, i8*, i8*, i8*)",
    "declare i8* @lip_range_create(i32, i8**)",
    "declare i8* @lip_method_call(i8*, i8*, i32, i8**)",
    "declare i8* @lip_input(i8*)",
    "declare i8* @lip_open(i8*, i8*)",
];

#[derive(Clone)]
struct FuncSig {
    name: String,
    params: Vec<String>,
    defaults: Vec<Option<Expr>>,
}

#[derive(Clone)]
enum Storage {
    Local(String),
    Global(String),
}

pub struct Codegen {
    // Module-level
    globals: Vec<(String, String)>, // (lipogram name, LLVM symbol without @)
    global_symbols: HashMap<String, String>,
    string_consts: Vec<String>,
    strings: Vec<String>,
    functions: HashMap<String, FuncSig>,
    function_order: Vec<String>,
    emitted_functions: Vec<String>,
    // Per-function state
    vars: HashMap<String, String>, // local name -> slot name without %
    local_names: HashSet<String>,
    local_slots: Vec<String>,
    extra_slots: Vec<String>,
    var_types: HashMap<String, LipType>,
    prologue: String,
    block_terminated: bool,
    loop_stack: Vec<(String, String)>, // (continue target, break target)
    current_func: Option<String>,
    top_level_scope: bool,
    // Counters
    temp_counter: usize,
    slot_counter: usize,
    label_counter: usize,
}

impl Codegen {
    pub fn new(_module_name: &str) -> Self {
        Self {
            globals: Vec::new(),
            global_symbols: HashMap::new(),
            string_consts: Vec::new(),
            strings: Vec::new(),
            functions: HashMap::new(),
            function_order: Vec::new(),
            emitted_functions: Vec::new(),
            vars: HashMap::new(),
            local_names: HashSet::new(),
            local_slots: Vec::new(),
            extra_slots: Vec::new(),
            var_types: HashMap::new(),
            prologue: String::new(),
            block_terminated: false,
            loop_stack: Vec::new(),
            current_func: None,
            top_level_scope: false,
            temp_counter: 0,
            slot_counter: 0,
            label_counter: 0,
        }
    }

    fn next_temp(&mut self) -> String {
        self.temp_counter += 1;
        format!("%t{}", self.temp_counter)
    }

    fn next_slot(&mut self) -> String {
        self.slot_counter += 1;
        format!(".slot{}", self.slot_counter)
    }

    fn next_label(&mut self) -> String {
        self.label_counter += 1;
        format!("L{}", self.label_counter)
    }

    fn err<T>(&self, msg: impl Into<String>) -> CodegenResult<T> {
        Err(Diagnostic::error(msg.into(), Location::unknown()))
    }

    fn reserve_slot(&mut self) -> String {
        let slot = self.next_slot();
        writeln!(self.prologue, "  %{slot} = alloca %Value").unwrap();
        slot
    }

    fn reserve_i64_slot(&mut self) -> String {
        let slot = self.next_slot();
        writeln!(self.prologue, "  %{slot} = alloca i64").unwrap();
        slot
    }

    fn reserve_array_slot(&mut self, count: usize) -> String {
        let slot = self.next_slot();
        writeln!(self.prologue, "  %{slot} = alloca i8*, i32 {count}").unwrap();
        slot
    }

    /// Reserve a `%Value` slot that owns one payload reference and is
    /// released automatically when the enclosing function exits. The slot is
    /// initialised to `none` in the function prologue so cleanup is always safe.
    fn reserve_cleanup_slot(&mut self) -> String {
        let slot = self.reserve_slot();
        let t1 = self.next_temp();
        let t2 = self.next_temp();
        writeln!(self.prologue, "  {t1} = insertvalue %Value undef, i8 3, 0").unwrap();
        writeln!(self.prologue, "  {t2} = insertvalue %Value {t1}, i64 0, 1").unwrap();
        writeln!(self.prologue, "  store %Value {t2}, %Value* %{slot}").unwrap();
        self.extra_slots.push(slot.clone());
        slot
    }

    fn add_string(&mut self, s: &str) -> String {
        if let Some(pos) = self.strings.iter().position(|x| x == s) {
            return format!("str{}", pos + 1);
        }
        let name = format!("str{}", self.string_consts.len() + 1);
        let bytes = s.as_bytes();
        let mut escaped = String::new();
        for b in bytes {
            match *b {
                b'"' => escaped.push_str("\\22"),
                b'\\' => escaped.push_str("\\5C"),
                0x20..=0x7E => escaped.push(*b as char),
                _ => escaped.push_str(&format!("\\{:02X}", b)),
            }
        }
        escaped.push_str("\\00");
        self.string_consts.push(format!(
            "@{name} = private constant [{} x i8] c\"{escaped}\"",
            bytes.len() + 1
        ));
        self.strings.push(s.to_string());
        name
    }

    fn emit_label(&mut self, out: &mut String, label: &str) {
        if !self.block_terminated {
            writeln!(out, "  br label %{label}").unwrap();
        }
        writeln!(out, "{label}:").unwrap();
        self.block_terminated = false;
    }

    fn terminate(&mut self, out: &mut String, inst: &str) {
        writeln!(out, "  {inst}").unwrap();
        self.block_terminated = true;
    }

    fn emit_unreachable(&mut self, _out: &mut String) -> CodegenResult<()> {
        if self.block_terminated {
            return self.err("unreachable statement after terminator");
        }
        Ok(())
    }

    // ---- Value/aggregate construction helpers ----

    fn emit_value_const(&mut self, out: &mut String, tag: i8, payload: i64) -> String {
        let t1 = self.next_temp();
        let t2 = self.next_temp();
        writeln!(out, "  {t1} = insertvalue %Value undef, i8 {tag}, 0").unwrap();
        writeln!(out, "  {t2} = insertvalue %Value {t1}, i64 {payload}, 1").unwrap();
        t2
    }

    fn emit_value_bool(&mut self, out: &mut String, cond: &str) -> String {
        let ext = self.next_temp();
        writeln!(out, "  {ext} = zext i1 {cond} to i64").unwrap();
        let t1 = self.next_temp();
        let t2 = self.next_temp();
        writeln!(out, "  {t1} = insertvalue %Value undef, i8 2, 0").unwrap();
        writeln!(out, "  {t2} = insertvalue %Value {t1}, i64 {ext}, 1").unwrap();
        t2
    }

    fn emit_value_decimal_bits(&mut self, out: &mut String, bits: &str) -> String {
        let t1 = self.next_temp();
        let t2 = self.next_temp();
        writeln!(out, "  {t1} = insertvalue %Value undef, i8 1, 0").unwrap();
        writeln!(out, "  {t2} = insertvalue %Value {t1}, i64 {bits}, 1").unwrap();
        t2
    }

    fn emit_value_int_bits(&mut self, out: &mut String, value: &str) -> String {
        let t1 = self.next_temp();
        let t2 = self.next_temp();
        writeln!(out, "  {t1} = insertvalue %Value undef, i8 0, 0").unwrap();
        writeln!(out, "  {t2} = insertvalue %Value {t1}, i64 {value}, 1").unwrap();
        t2
    }

    fn make_wrapper(&mut self, out: &mut String, val: &str) -> String {
        let tag = self.next_temp();
        let payload = self.next_temp();
        let ptr = self.next_temp();
        writeln!(out, "  {tag} = extractvalue %Value {val}, 0").unwrap();
        writeln!(out, "  {payload} = extractvalue %Value {val}, 1").unwrap();
        writeln!(
            out,
            "  {ptr} = call i8* @lip_value_from_struct(i8 {tag}, i64 {payload})"
        )
        .unwrap();
        ptr
    }

    fn extract_wrapper_result(&mut self, out: &mut String, wrapper: &str) -> String {
        let tag = self.next_temp();
        let payload = self.next_temp();
        writeln!(
            out,
            "  {tag} = call i8 @lip_value_extract_tag(i8* {wrapper})"
        )
        .unwrap();
        writeln!(
            out,
            "  {payload} = call i64 @lip_value_extract_payload(i8* {wrapper})"
        )
        .unwrap();
        writeln!(out, "  call void @lip_release(i8* {wrapper})").unwrap();
        let t1 = self.next_temp();
        let t2 = self.next_temp();
        writeln!(out, "  {t1} = insertvalue %Value undef, i8 {tag}, 0").unwrap();
        writeln!(out, "  {t2} = insertvalue %Value {t1}, i64 {payload}, 1").unwrap();
        t2
    }

    fn emit_release(&mut self, out: &mut String, val: &str) {
        let tag = self.next_temp();
        let payload = self.next_temp();
        writeln!(out, "  {tag} = extractvalue %Value {val}, 0").unwrap();
        writeln!(out, "  {payload} = extractvalue %Value {val}, 1").unwrap();
        writeln!(
            out,
            "  call void @lip_release_from_struct(i8 {tag}, i64 {payload}, i32 1)"
        )
        .unwrap();
    }

    fn emit_retain(&mut self, out: &mut String, val: &str) {
        let tag = self.next_temp();
        let payload = self.next_temp();
        writeln!(out, "  {tag} = extractvalue %Value {val}, 0").unwrap();
        writeln!(out, "  {payload} = extractvalue %Value {val}, 1").unwrap();
        writeln!(
            out,
            "  call void @lip_retain_from_struct(i8 {tag}, i64 {payload})"
        )
        .unwrap();
    }

    fn emit_runtime_binop(
        &mut self,
        out: &mut String,
        sym: &str,
        lval: &str,
        rval: &str,
    ) -> String {
        let lwrap = self.make_wrapper(out, lval);
        let rwrap = self.make_wrapper(out, rval);
        let res = self.next_temp();
        writeln!(out, "  {res} = call i8* @{sym}(i8* {lwrap}, i8* {rwrap})").unwrap();
        writeln!(out, "  call void @lip_release(i8* {lwrap})").unwrap();
        writeln!(out, "  call void @lip_release(i8* {rwrap})").unwrap();
        let out_val = self.extract_wrapper_result(out, &res);
        self.emit_release(out, lval);
        self.emit_release(out, rval);
        out_val
    }

    fn emit_runtime_unary(&mut self, out: &mut String, sym: &str, val: &str) -> String {
        let wrap = self.make_wrapper(out, val);
        let res = self.next_temp();
        writeln!(out, "  {res} = call i8* @{sym}(i8* {wrap})").unwrap();
        writeln!(out, "  call void @lip_release(i8* {wrap})").unwrap();
        let out_val = self.extract_wrapper_result(out, &res);
        self.emit_release(out, val);
        out_val
    }

    // ---- Type tracking ----

    fn snapshot_types(&self) -> HashMap<String, LipType> {
        self.var_types.clone()
    }

    fn merge_type_maps(maps: &[HashMap<String, LipType>]) -> HashMap<String, LipType> {
        let mut keys: HashSet<String> = HashSet::new();
        for m in maps {
            keys.extend(m.keys().cloned());
        }
        let mut out = HashMap::new();
        for k in keys {
            let first = maps
                .first()
                .and_then(|m| m.get(&k).copied())
                .unwrap_or(LipType::Unknown);
            let mut merged = first;
            for m in maps.iter().skip(1) {
                let v = m.get(&k).copied().unwrap_or(LipType::Unknown);
                merged = merged.merge_with(v);
            }
            out.insert(k, merged);
        }
        out
    }

    fn var_storage(&self, name: &str) -> Option<Storage> {
        if self.top_level_scope {
            self.global_symbols
                .get(name)
                .map(|s| Storage::Global(s.clone()))
        } else if self.local_names.contains(name) {
            self.vars.get(name).map(|s| Storage::Local(s.clone()))
        } else {
            self.global_symbols
                .get(name)
                .map(|s| Storage::Global(s.clone()))
        }
    }

    fn storage_is_local(&self, name: &str) -> bool {
        !self.top_level_scope && self.local_names.contains(name)
    }

    fn get_var_type(&self, name: &str) -> LipType {
        if self.storage_is_local(name) || self.top_level_scope {
            self.var_types
                .get(name)
                .copied()
                .unwrap_or(LipType::Unknown)
        } else {
            LipType::Unknown
        }
    }

    fn set_var_type(&mut self, name: &str, ty: LipType) {
        if self.storage_is_local(name) || self.top_level_scope {
            self.var_types.insert(name.to_string(), ty);
        }
    }

    fn expr_type(&self, expr: &Expr) -> LipType {
        match expr {
            Expr::Int(_) => LipType::Int,
            Expr::Decimal(_) => LipType::Decimal,
            Expr::Bool(_) => LipType::Bool,
            Expr::None => LipType::None,
            Expr::String(_) => LipType::String,
            Expr::Var(name) => self.get_var_type(name),
            Expr::BinOp { left, op, right } => {
                let lt = self.expr_type(left);
                let rt = self.expr_type(right);
                match op {
                    BinOp::Add => match (lt, rt) {
                        (LipType::Int, LipType::Int) => LipType::Int,
                        (LipType::String, LipType::String) => LipType::String,
                        (LipType::Decimal, LipType::Decimal)
                        | (LipType::Int, LipType::Decimal)
                        | (LipType::Decimal, LipType::Int) => LipType::Decimal,
                        _ => LipType::Unknown,
                    },
                    BinOp::Sub | BinOp::Mul => match (lt, rt) {
                        (LipType::Int, LipType::Int) => LipType::Int,
                        (LipType::Decimal, LipType::Decimal)
                        | (LipType::Int, LipType::Decimal)
                        | (LipType::Decimal, LipType::Int) => LipType::Decimal,
                        _ => LipType::Unknown,
                    },
                    BinOp::Div => match (lt, rt) {
                        (LipType::Int, LipType::Int)
                        | (LipType::Decimal, LipType::Decimal)
                        | (LipType::Int, LipType::Decimal)
                        | (LipType::Decimal, LipType::Int) => LipType::Decimal,
                        _ => LipType::Unknown,
                    },
                    BinOp::Mod => match (lt, rt) {
                        (LipType::Int, LipType::Int) => LipType::Int,
                        (LipType::Decimal, LipType::Decimal)
                        | (LipType::Int, LipType::Decimal)
                        | (LipType::Decimal, LipType::Int) => LipType::Decimal,
                        _ => LipType::Unknown,
                    },
                    BinOp::Pow => LipType::Unknown,
                    BinOp::Eq
                    | BinOp::Ne
                    | BinOp::Gt
                    | BinOp::Lt
                    | BinOp::Ge
                    | BinOp::Le
                    | BinOp::And
                    | BinOp::Or
                    | BinOp::Is
                    | BinOp::IsNot
                    | BinOp::In
                    | BinOp::NotIn => LipType::Bool,
                }
            }
            Expr::UnaryOp { op, operand } => match op {
                UnaryOp::Neg => match self.expr_type(operand) {
                    LipType::Int => LipType::Int,
                    LipType::Decimal => LipType::Decimal,
                    _ => LipType::Unknown,
                },
                UnaryOp::Not => LipType::Bool,
            },
            Expr::Call { func, .. } => match func.as_ref() {
                Expr::Var(name) => match name.as_str() {
                    "integer" => LipType::Int,
                    "decimal" => LipType::Decimal,
                    "bool" => LipType::Bool,
                    "string" => LipType::String,
                    "len" => LipType::Int,
                    _ => LipType::Unknown,
                },
                _ => LipType::Unknown,
            },
            _ => LipType::Unknown,
        }
    }

    // ---- Expression emission ----

    fn emit_expr(&mut self, expr: &Expr, out: &mut String) -> CodegenResult<String> {
        match expr {
            Expr::Int(n) => Ok(self.emit_value_const(out, 0, *n)),
            Expr::Decimal(d) => Ok(self.emit_value_const(out, 1, d.to_bits() as i64)),
            Expr::Bool(b) => Ok(self.emit_value_const(out, 2, i64::from(*b))),
            Expr::None => Ok(self.emit_value_const(out, 3, 0)),
            Expr::String(s) => {
                let sym = self.add_string(s);
                let len = s.len() + 1;
                let gep = self.next_temp();
                writeln!(
                    out,
                    "  {gep} = getelementptr [{len} x i8], [{len} x i8]* @{sym}, i32 0, i32 0"
                )
                .unwrap();
                let bits = self.next_temp();
                writeln!(out, "  {bits} = ptrtoint i8* {gep} to i64").unwrap();
                let t1 = self.next_temp();
                let t2 = self.next_temp();
                writeln!(out, "  {t1} = insertvalue %Value undef, i8 9, 0").unwrap();
                writeln!(out, "  {t2} = insertvalue %Value {t1}, i64 {bits}, 1").unwrap();
                Ok(t2)
            }
            Expr::Var(name) => self.emit_var_read(name, out),
            Expr::BinOp { left, op, right } => {
                let lt = self.expr_type(left);
                let rt = self.expr_type(right);
                let lval = self.emit_expr(left, out)?;
                let rval = self.emit_expr(right, out)?;

                let native_applicable = match op {
                    BinOp::Add | BinOp::Sub | BinOp::Mul => {
                        (lt == LipType::Int && rt == LipType::Int)
                            || (lt == LipType::Decimal && rt == LipType::Decimal)
                            || ((lt == LipType::Int && rt == LipType::Decimal)
                                || (lt == LipType::Decimal && rt == LipType::Int))
                    }
                    // Comparisons require matching operand types in the
                    // reference interpreter (mixed int/decimal comparisons
                    // are runtime errors). Only optimise same-type cases;
                    // equality on collections/strings/mixed values goes
                    // through the runtime deep-equality helper.
                    BinOp::Gt | BinOp::Lt | BinOp::Ge | BinOp::Le => {
                        (lt == LipType::Int && rt == LipType::Int)
                            || (lt == LipType::Decimal && rt == LipType::Decimal)
                    }
                    BinOp::Eq | BinOp::Ne => {
                        (lt == LipType::Int && rt == LipType::Int)
                            || (lt == LipType::Decimal && rt == LipType::Decimal)
                    }
                    _ => false,
                };
                if native_applicable {
                    let res = self.emit_native_binop(*op, lt, rt, &lval, &rval, out);
                    self.emit_release(out, &lval);
                    self.emit_release(out, &rval);
                    return Ok(res);
                }
                let sym = match op {
                    BinOp::Add => "lip_add",
                    BinOp::Sub => "lip_sub",
                    BinOp::Mul => "lip_mul",
                    BinOp::Div => "lip_div",
                    BinOp::Mod => "lip_mod",
                    BinOp::Pow => "lip_pow",
                    BinOp::Eq => "lip_eq",
                    BinOp::Ne => "lip_ne",
                    BinOp::Lt => "lip_lt",
                    BinOp::Le => "lip_le",
                    BinOp::Gt => "lip_gt",
                    BinOp::Ge => "lip_ge",
                    BinOp::And => "lip_and",
                    BinOp::Or => "lip_or",
                    BinOp::Is => "lip_is",
                    BinOp::IsNot => "lip_is_not",
                    BinOp::In => "lip_in",
                    BinOp::NotIn => "lip_not_in",
                };
                Ok(self.emit_runtime_binop(out, sym, &lval, &rval))
            }
            Expr::UnaryOp { op, operand } => {
                let ot = self.expr_type(operand);
                let val = self.emit_expr(operand, out)?;
                if *op == UnaryOp::Neg && ot == LipType::Int {
                    let payload = self.next_temp();
                    let neg = self.next_temp();
                    writeln!(out, "  {payload} = extractvalue %Value {val}, 1").unwrap();
                    writeln!(out, "  {neg} = sub i64 0, {payload}").unwrap();
                    let res = self.emit_value_int_bits(out, &neg);
                    self.emit_release(out, &val);
                    return Ok(res);
                }
                if *op == UnaryOp::Neg && ot == LipType::Decimal {
                    let payload = self.next_temp();
                    let dbl = self.next_temp();
                    let neg = self.next_temp();
                    let bits = self.next_temp();
                    writeln!(out, "  {payload} = extractvalue %Value {val}, 1").unwrap();
                    writeln!(out, "  {dbl} = bitcast i64 {payload} to double").unwrap();
                    writeln!(out, "  {neg} = fneg double {dbl}").unwrap();
                    writeln!(out, "  {bits} = bitcast double {neg} to i64").unwrap();
                    let res = self.emit_value_decimal_bits(out, &bits);
                    self.emit_release(out, &val);
                    return Ok(res);
                }
                let sym = match op {
                    UnaryOp::Neg => "lip_neg",
                    UnaryOp::Not => "lip_not",
                };
                Ok(self.emit_runtime_unary(out, sym, &val))
            }
            Expr::Call { func, args } => self.emit_call(func, args, out),
            Expr::List(items) => self.emit_collection(items, CollectionKind::List, out),
            Expr::Tuple(items) => self.emit_collection(items, CollectionKind::Tuple, out),
            Expr::Set(items) => self.emit_collection(items, CollectionKind::Set, out),
            Expr::Dict(pairs) => self.emit_dict(pairs, out),
            Expr::Index { obj, index } => {
                let oval = self.emit_expr(obj, out)?;
                let ival = self.emit_expr(index, out)?;
                let owrap = self.make_wrapper(out, &oval);
                let iwrap = self.make_wrapper(out, &ival);
                let res = self.next_temp();
                writeln!(out, "  {res} = call i8* @lip_index(i8* {owrap}, i8* {iwrap})").unwrap();
                writeln!(out, "  call void @lip_release(i8* {owrap})").unwrap();
                writeln!(out, "  call void @lip_release(i8* {iwrap})").unwrap();
                let out_val = self.extract_wrapper_result(out, &res);
                self.emit_release(out, &oval);
                self.emit_release(out, &ival);
                Ok(out_val)
            }
            Expr::Slice {
                obj,
                start,
                stop,
                step,
            } => {
                let oval = self.emit_expr(obj, out)?;
                let mut opt_vals: Vec<Option<String>> = Vec::new();
                let mut opt_wraps: Vec<Option<String>> = Vec::new();
                for opt in [start, stop, step] {
                    let w = if let Some(e) = opt {
                        let v = self.emit_expr(e, out)?;
                        let w = self.make_wrapper(out, &v);
                        opt_vals.push(Some(v));
                        Some(w)
                    } else {
                        opt_vals.push(None);
                        None
                    };
                    opt_wraps.push(w);
                }
                let owrap = self.make_wrapper(out, &oval);
                let null_i8 = "null";
                let s_ptr = opt_wraps[0].as_deref().unwrap_or(null_i8);
                let e_ptr = opt_wraps[1].as_deref().unwrap_or(null_i8);
                let st_ptr = opt_wraps[2].as_deref().unwrap_or(null_i8);
                let res = self.next_temp();
                writeln!(
                    out,
                    "  {res} = call i8* @lip_slice(i8* {owrap}, i8* {s_ptr}, i8* {e_ptr}, i8* {st_ptr})"
                )
                .unwrap();
                writeln!(out, "  call void @lip_release(i8* {owrap})").unwrap();
                for w in opt_wraps.iter().flatten() {
                    writeln!(out, "  call void @lip_release(i8* {w})").unwrap();
                }
                let out_val = self.extract_wrapper_result(out, &res);
                self.emit_release(out, &oval);
                for v in opt_vals.iter().flatten() {
                    self.emit_release(out, v);
                }
                Ok(out_val)
            }
            Expr::Attribute { obj: _, name } => {
                self.err(format!(
                    "attribute '{name}' is not supported in this context (module imports must be resolved before codegen)"
                ))
            }
        }
    }

    fn emit_native_binop(
        &mut self,
        op: BinOp,
        lt: LipType,
        rt: LipType,
        lval: &str,
        rval: &str,
        out: &mut String,
    ) -> String {
        if lt == LipType::Int && rt == LipType::Int {
            let lp = self.next_temp();
            let rp = self.next_temp();
            writeln!(out, "  {lp} = extractvalue %Value {lval}, 1").unwrap();
            writeln!(out, "  {rp} = extractvalue %Value {rval}, 1").unwrap();
            match op {
                BinOp::Add | BinOp::Sub | BinOp::Mul => {
                    let res = self.next_temp();
                    let inst = match op {
                        BinOp::Add => "add",
                        BinOp::Sub => "sub",
                        BinOp::Mul => "mul",
                        _ => unreachable!(),
                    };
                    writeln!(out, "  {res} = {inst} i64 {lp}, {rp}").unwrap();
                    return self.emit_value_int_bits(out, &res);
                }
                BinOp::Eq | BinOp::Ne | BinOp::Gt | BinOp::Lt | BinOp::Ge | BinOp::Le => {
                    let pred = match op {
                        BinOp::Eq => "eq",
                        BinOp::Ne => "ne",
                        BinOp::Gt => "sgt",
                        BinOp::Lt => "slt",
                        BinOp::Ge => "sge",
                        BinOp::Le => "sle",
                        _ => unreachable!(),
                    };
                    let cmp = self.next_temp();
                    writeln!(out, "  {cmp} = icmp {pred} i64 {lp}, {rp}").unwrap();
                    return self.emit_value_bool(out, &cmp);
                }
                _ => unreachable!(),
            }
        }
        // Decimal and mixed paths
        let l_bits = self.next_temp();
        let r_bits = self.next_temp();
        writeln!(out, "  {l_bits} = extractvalue %Value {lval}, 1").unwrap();
        writeln!(out, "  {r_bits} = extractvalue %Value {rval}, 1").unwrap();
        let ld = if lt == LipType::Int {
            let t = self.next_temp();
            writeln!(out, "  {t} = sitofp i64 {l_bits} to double").unwrap();
            t
        } else {
            let t = self.next_temp();
            writeln!(out, "  {t} = bitcast i64 {l_bits} to double").unwrap();
            t
        };
        let rd = if rt == LipType::Int {
            let t = self.next_temp();
            writeln!(out, "  {t} = sitofp i64 {r_bits} to double").unwrap();
            t
        } else {
            let t = self.next_temp();
            writeln!(out, "  {t} = bitcast i64 {r_bits} to double").unwrap();
            t
        };
        match op {
            BinOp::Add | BinOp::Sub | BinOp::Mul => {
                let res = self.next_temp();
                let inst = match op {
                    BinOp::Add => "fadd",
                    BinOp::Sub => "fsub",
                    BinOp::Mul => "fmul",
                    _ => unreachable!(),
                };
                writeln!(out, "  {res} = {inst} double {ld}, {rd}").unwrap();
                let bits = self.next_temp();
                writeln!(out, "  {bits} = bitcast double {res} to i64").unwrap();
                self.emit_value_decimal_bits(out, &bits)
            }
            BinOp::Eq | BinOp::Ne | BinOp::Gt | BinOp::Lt | BinOp::Ge | BinOp::Le => {
                let pred = match op {
                    BinOp::Eq => "oeq",
                    BinOp::Ne => "une",
                    BinOp::Gt => "ogt",
                    BinOp::Lt => "olt",
                    BinOp::Ge => "oge",
                    BinOp::Le => "ole",
                    _ => unreachable!(),
                };
                let cmp = self.next_temp();
                writeln!(out, "  {cmp} = fcmp {pred} double {ld}, {rd}").unwrap();
                self.emit_value_bool(out, &cmp)
            }
            _ => unreachable!(),
        }
    }

    fn emit_collection(
        &mut self,
        items: &[Expr],
        kind: CollectionKind,
        out: &mut String,
    ) -> CodegenResult<String> {
        let mut vals = Vec::new();
        for item in items {
            let v = self.emit_expr(item, out)?;
            vals.push(v);
        }
        let n = vals.len();
        let arr = self.reserve_array_slot(n);
        let mut wrappers = Vec::new();
        for (i, v) in vals.iter().enumerate() {
            let w = self.make_wrapper(out, v);
            let ptr = self.next_temp();
            writeln!(out, "  {ptr} = getelementptr i8*, i8** %{arr}, i32 {i}").unwrap();
            writeln!(out, "  store i8* {w}, i8** {ptr}").unwrap();
            wrappers.push(w);
        }
        let tmp_arr = self.next_temp();
        writeln!(out, "  {tmp_arr} = getelementptr i8*, i8** %{arr}, i32 0").unwrap();
        let fn_name = match kind {
            CollectionKind::List => "lip_list_create",
            CollectionKind::Tuple => "lip_tuple_create",
            CollectionKind::Set => "lip_set_create",
        };
        let res = self.next_temp();
        writeln!(
            out,
            "  {res} = call i8* @{fn_name}(i32 {n}, i8** {tmp_arr})"
        )
        .unwrap();
        for w in &wrappers {
            writeln!(out, "  call void @lip_release(i8* {w})").unwrap();
        }
        let out_val = self.extract_wrapper_result(out, &res);
        for v in &vals {
            self.emit_release(out, v);
        }
        Ok(out_val)
    }

    fn emit_dict(&mut self, pairs: &[(Expr, Expr)], out: &mut String) -> CodegenResult<String> {
        let mut vals = Vec::new();
        for (k, v) in pairs {
            let kv = self.emit_expr(k, out)?;
            let vv = self.emit_expr(v, out)?;
            vals.push(kv);
            vals.push(vv);
        }
        let n_pairs = pairs.len();
        let arr = self.reserve_array_slot(n_pairs * 2);
        let mut wrappers = Vec::new();
        for (i, v) in vals.iter().enumerate() {
            let w = self.make_wrapper(out, v);
            let ptr = self.next_temp();
            writeln!(out, "  {ptr} = getelementptr i8*, i8** %{arr}, i32 {i}").unwrap();
            writeln!(out, "  store i8* {w}, i8** {ptr}").unwrap();
            wrappers.push(w);
        }
        let tmp_arr = self.next_temp();
        writeln!(out, "  {tmp_arr} = getelementptr i8*, i8** %{arr}, i32 0").unwrap();
        let res = self.next_temp();
        let total = vals.len();
        writeln!(
            out,
            "  {res} = call i8* @lip_dict_create(i32 {total}, i8** {tmp_arr})"
        )
        .unwrap();
        for w in &wrappers {
            writeln!(out, "  call void @lip_release(i8* {w})").unwrap();
        }
        let out_val = self.extract_wrapper_result(out, &res);
        for v in &vals {
            self.emit_release(out, v);
        }
        Ok(out_val)
    }

    fn emit_builtin_call(
        &mut self,
        name: &str,
        args: &[Expr],
        out: &mut String,
    ) -> CodegenResult<String> {
        match name {
            "len" | "string" | "integer" | "decimal" | "bool" => {
                if args.len() != 1 {
                    return self.err(format!("{name}() takes exactly one argument"));
                }
                let val = self.emit_expr(&args[0], out)?;
                let sym = match name {
                    "len" => "lip_len",
                    "string" => "lip_string",
                    "integer" => "lip_integer",
                    "decimal" => "lip_decimal",
                    "bool" => "lip_bool",
                    _ => unreachable!(),
                };
                Ok(self.emit_runtime_unary(out, sym, &val))
            }
            "range" => {
                if args.is_empty() || args.len() > 3 {
                    return self.err("range() takes 1 to 3 arguments");
                }
                let mut vals = Vec::new();
                for a in args {
                    let v = self.emit_expr(a, out)?;
                    vals.push(v);
                }
                let n = vals.len();
                let arr = self.reserve_array_slot(n);
                let mut wrappers = Vec::new();
                for (i, v) in vals.iter().enumerate() {
                    let w = self.make_wrapper(out, v);
                    let ptr = self.next_temp();
                    writeln!(out, "  {ptr} = getelementptr i8*, i8** %{arr}, i32 {i}").unwrap();
                    writeln!(out, "  store i8* {w}, i8** {ptr}").unwrap();
                    wrappers.push(w);
                }
                let tmp_arr = self.next_temp();
                writeln!(out, "  {tmp_arr} = getelementptr i8*, i8** %{arr}, i32 0").unwrap();
                let res = self.next_temp();
                writeln!(
                    out,
                    "  {res} = call i8* @lip_range_create(i32 {n}, i8** {tmp_arr})"
                )
                .unwrap();
                for w in &wrappers {
                    writeln!(out, "  call void @lip_release(i8* {w})").unwrap();
                }
                let out_val = self.extract_wrapper_result(out, &res);
                for v in &vals {
                    self.emit_release(out, v);
                }
                Ok(out_val)
            }
            "input" => {
                if args.len() > 1 {
                    return self.err("input() takes at most one argument");
                }
                let w = if args.len() == 1 {
                    let v = self.emit_expr(&args[0], out)?;
                    let w = self.make_wrapper(out, &v);
                    Some((v, w))
                } else {
                    None
                };
                let ptr = match &w {
                    Some((_, w)) => w.as_str(),
                    None => "null",
                };
                let res = self.next_temp();
                writeln!(out, "  {res} = call i8* @lip_input(i8* {ptr})").unwrap();
                if let Some((v, w)) = w {
                    writeln!(out, "  call void @lip_release(i8* {w})").unwrap();
                    self.emit_release(out, &v);
                }
                Ok(self.extract_wrapper_result(out, &res))
            }
            "open" => {
                if args.is_empty() || args.len() > 2 {
                    return self.err("open() takes 1 or 2 arguments");
                }
                let mut vals = Vec::new();
                for a in args {
                    let v = self.emit_expr(a, out)?;
                    vals.push(v);
                }
                let w1 = self.make_wrapper(out, &vals[0]);
                let w2 = if vals.len() > 1 {
                    Some(self.make_wrapper(out, &vals[1]))
                } else {
                    None
                };
                let ptr2 = w2.as_deref().unwrap_or("null");
                let res = self.next_temp();
                writeln!(out, "  {res} = call i8* @lip_open(i8* {w1}, i8* {ptr2})").unwrap();
                writeln!(out, "  call void @lip_release(i8* {w1})").unwrap();
                if let Some(w) = &w2 {
                    writeln!(out, "  call void @lip_release(i8* {w})").unwrap();
                }
                let out_val = self.extract_wrapper_result(out, &res);
                for v in &vals {
                    self.emit_release(out, v);
                }
                Ok(out_val)
            }
            "pow" => {
                if args.len() != 2 {
                    return self.err("pow() takes exactly two arguments");
                }
                let base = self.emit_expr(&args[0], out)?;
                let exp = self.emit_expr(&args[1], out)?;
                let bw = self.make_wrapper(out, &base);
                let ew = self.make_wrapper(out, &exp);
                let res = self.next_temp();
                writeln!(out, "  {res} = call i8* @lip_pow(i8* {bw}, i8* {ew})").unwrap();
                writeln!(out, "  call void @lip_release(i8* {bw})").unwrap();
                writeln!(out, "  call void @lip_release(i8* {ew})").unwrap();
                let out_val = self.extract_wrapper_result(out, &res);
                self.emit_release(out, &base);
                self.emit_release(out, &exp);
                Ok(out_val)
            }
            "ValueError" | "TypeError" => self.err(format!(
                "{name}() exceptions are not supported by the native compiler"
            )),
            "print" => self.err("print is a statement in Lipogram"),
            _ => self.err(format!("unknown builtin '{name}'")),
        }
    }

    fn emit_call(&mut self, func: &Expr, args: &[Expr], out: &mut String) -> CodegenResult<String> {
        match func {
            Expr::Var(name) => {
                if matches!(
                    name.as_str(),
                    "len"
                        | "string"
                        | "integer"
                        | "decimal"
                        | "bool"
                        | "range"
                        | "input"
                        | "open"
                        | "pow"
                        | "ValueError"
                        | "TypeError"
                        | "print"
                ) {
                    return self.emit_builtin_call(name, args, out);
                }
                let sig = self.functions.get(name).cloned().ok_or_else(|| {
                    Diagnostic::error(format!("'{name}' is not callable"), Location::unknown())
                })?;
                let total = sig.params.len();
                let min_args = total - sig.defaults.iter().filter(|d| d.is_some()).count();
                if args.len() < min_args || args.len() > total {
                    return self.err(format!(
                        "Function '{name}' takes {total} arguments but {} were given",
                        args.len()
                    ));
                }
                let mut arg_vals = Vec::new();
                for a in args {
                    let v = self.emit_expr(a, out)?;
                    arg_vals.push(v);
                }
                for i in args.len()..total {
                    let def = sig.defaults[i].clone().ok_or_else(|| {
                        Diagnostic::error(
                            format!("Missing argument for parameter in '{name}'"),
                            Location::unknown(),
                        )
                    })?;
                    let v = self.emit_expr(&def, out)?;
                    arg_vals.push(v);
                }
                let arg_list = arg_vals
                    .iter()
                    .map(|v| format!("%Value {v}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                let res = self.next_temp();
                writeln!(out, "  {res} = call %Value @{name}({arg_list})").unwrap();
                // Ownership of argument references transfers to the callee.
                Ok(res)
            }
            Expr::Attribute { obj, name } => {
                let oval = self.emit_expr(obj, out)?;
                let mut arg_vals = Vec::new();
                for a in args {
                    let v = self.emit_expr(a, out)?;
                    arg_vals.push(v);
                }
                let method_sym = self.add_string(name);
                let method_len = name.len() + 1;
                let method_gep = self.next_temp();
                writeln!(
                    out,
                    "  {method_gep} = getelementptr [{method_len} x i8], [{method_len} x i8]* @{method_sym}, i32 0, i32 0"
                )
                .unwrap();
                let n = arg_vals.len();
                let arr = if n > 0 {
                    self.reserve_array_slot(n)
                } else {
                    String::new()
                };
                let mut wrappers = Vec::new();
                for (i, v) in arg_vals.iter().enumerate() {
                    let w = self.make_wrapper(out, v);
                    let ptr = self.next_temp();
                    writeln!(out, "  {ptr} = getelementptr i8*, i8** %{arr}, i32 {i}").unwrap();
                    writeln!(out, "  store i8* {w}, i8** {ptr}").unwrap();
                    wrappers.push(w);
                }
                let arr_ptr = if n > 0 {
                    let p = self.next_temp();
                    writeln!(out, "  {p} = getelementptr i8*, i8** %{arr}, i32 0").unwrap();
                    p
                } else {
                    "null".to_string()
                };
                let owrap = self.make_wrapper(out, &oval);
                let res = self.next_temp();
                writeln!(
                    out,
                    "  {res} = call i8* @lip_method_call(i8* {owrap}, i8* {method_gep}, i32 {n}, i8** {arr_ptr})"
                )
                .unwrap();
                writeln!(out, "  call void @lip_release(i8* {owrap})").unwrap();
                for w in &wrappers {
                    writeln!(out, "  call void @lip_release(i8* {w})").unwrap();
                }
                let out_val = self.extract_wrapper_result(out, &res);
                self.emit_release(out, &oval);
                for v in &arg_vals {
                    self.emit_release(out, v);
                }
                Ok(out_val)
            }
            _ => self.err("function call expression not supported"),
        }
    }

    // ---- Statement emission ----

    fn emit_stmt(&mut self, stmt: &Statement, out: &mut String) -> CodegenResult<()> {
        self.emit_unreachable(out)?;
        match stmt {
            Statement::Expr(expr) => {
                let v = self.emit_expr(expr, out)?;
                self.emit_release(out, &v);
                Ok(())
            }
            Statement::Print { args } => {
                for (i, (arg, space_before)) in args.iter().enumerate() {
                    let v = self.emit_expr(arg, out)?;
                    let w = self.make_wrapper(out, &v);
                    if i > 0 && *space_before {
                        writeln!(out, "  call void @lip_print_space()").unwrap();
                    }
                    writeln!(out, "  call void @lip_print(i8* {w})").unwrap();
                    writeln!(out, "  call void @lip_release(i8* {w})").unwrap();
                    self.emit_release(out, &v);
                }
                writeln!(out, "  call void @lip_println()").unwrap();
                Ok(())
            }
            Statement::Assign { target, value } => match target {
                AssignTarget::Var(name) => {
                    let ty = self.expr_type(value);
                                        let val = self.emit_expr(value, out)?;
                    let storage = self.var_storage(name).ok_or_else(|| {
                        Diagnostic::error(
                            format!("undefined variable '{name}' in assignment"),
                            Location::unknown(),
                        )
                    })?;
                    let ptr = match &storage {
                        Storage::Local(slot) => format!("%{slot}"),
                        Storage::Global(sym) => format!("@{sym}"),
                    };
                    let old = self.next_temp();
                    writeln!(out, "  {old} = load %Value, %Value* {ptr}").unwrap();
                    self.emit_release(out, &old);
                    writeln!(out, "  store %Value {val}, %Value* {ptr}").unwrap();
                    self.set_var_type(name, ty);
                    Ok(())
                }
                AssignTarget::Index { obj, index } => {
                    let oval = self.emit_expr(obj, out)?;
                    let ival = self.emit_expr(index, out)?;
                    let vval = self.emit_expr(value, out)?;
                    let ow = self.make_wrapper(out, &oval);
                    let iw = self.make_wrapper(out, &ival);
                    let vw = self.make_wrapper(out, &vval);
                    let res = self.next_temp();
                    writeln!(
                        out,
                        "  {res} = call i8* @lip_set_index(i8* {ow}, i8* {iw}, i8* {vw})"
                    )
                    .unwrap();
                    writeln!(out, "  call void @lip_release(i8* {res})").unwrap();
                    writeln!(out, "  call void @lip_release(i8* {ow})").unwrap();
                    writeln!(out, "  call void @lip_release(i8* {iw})").unwrap();
                    writeln!(out, "  call void @lip_release(i8* {vw})").unwrap();
                    self.emit_release(out, &oval);
                    self.emit_release(out, &ival);
                    self.emit_release(out, &vval);
                    Ok(())
                }
                AssignTarget::Slice {
                    obj,
                    start,
                    stop,
                    step,
                } => {
                    let oval = self.emit_expr(obj, out)?;
                    let mut opt_vals: Vec<Option<String>> = Vec::new();
                    let mut opt_wraps: Vec<Option<String>> = Vec::new();
                    for opt in [start, stop, step] {
                        if let Some(e) = opt {
                            let v = self.emit_expr(e, out)?;
                            let w = self.make_wrapper(out, &v);
                            opt_vals.push(Some(v));
                            opt_wraps.push(Some(w));
                        } else {
                            opt_vals.push(None);
                            opt_wraps.push(None);
                        }
                    }
                    let vval = self.emit_expr(value, out)?;
                    let ow = self.make_wrapper(out, &oval);
                    let vw = self.make_wrapper(out, &vval);
                    let s_ptr = opt_wraps[0].as_deref().unwrap_or("null");
                    let e_ptr = opt_wraps[1].as_deref().unwrap_or("null");
                    let st_ptr = opt_wraps[2].as_deref().unwrap_or("null");
                    let res = self.next_temp();
                    writeln!(
                        out,
                        "  {res} = call i8* @lip_set_slice(i8* {ow}, i8* {s_ptr}, i8* {e_ptr}, i8* {st_ptr}, i8* {vw})"
                    )
                    .unwrap();
                    writeln!(out, "  call void @lip_release(i8* {res})").unwrap();
                    writeln!(out, "  call void @lip_release(i8* {ow})").unwrap();
                    writeln!(out, "  call void @lip_release(i8* {vw})").unwrap();
                    for w in opt_wraps.iter().flatten() {
                        writeln!(out, "  call void @lip_release(i8* {w})").unwrap();
                    }
                    self.emit_release(out, &oval);
                    self.emit_release(out, &vval);
                    for v in opt_vals.iter().flatten() {
                        self.emit_release(out, v);
                    }
                    Ok(())
                }
            },
            Statement::If { branches, orelse } => self.emit_if(branches, orelse, out),
            Statement::While { condition, body } => self.emit_while(condition, body, out),
            Statement::For {
                target,
                iterable,
                body,
            } => self.emit_for(target, iterable, body, out),
            Statement::FuncDef { name, .. } => {
                if self.current_func.is_some() || !self.top_level_scope {
                    self.err("nested function definitions are not supported by the native compiler")
                } else {
                    // Top-level definitions were emitted before main.
                    let _ = name;
                    Ok(())
                }
            }
            Statement::Return { value } => {
                if self.current_func.is_none() {
                    return self.err("return outside of function");
                }
                let val = if let Some(v) = value {
                    self.emit_expr(v, out)?
                } else {
                    self.emit_value_const(out, 3, 0)
                };
                self.emit_local_cleanup(out);
                self.terminate(out, &format!("ret %Value {val}"));
                Ok(())
            }
            Statement::Break => {
                let target = self
                    .loop_stack
                    .last()
                    .map(|(_, exit)| exit.clone())
                    .ok_or_else(|| {
                        Diagnostic::error("break outside loop".to_string(), Location::unknown())
                    })?;
                self.terminate(out, &format!("br label %{target}"));
                Ok(())
            }
            Statement::Continue => {
                let target = self
                    .loop_stack
                    .last()
                    .map(|(cont, _)| cont.clone())
                    .ok_or_else(|| {
                        Diagnostic::error("continue outside loop".to_string(), Location::unknown())
                    })?;
                self.terminate(out, &format!("br label %{target}"));
                Ok(())
            }
            Statement::Global { .. } => Ok(()),
            Statement::Nonlocal { .. } => {
                self.err("nonlocal is not supported by the native compiler (nested functions are deferred)")
            }
            Statement::Import { module, .. } => self.err(format!(
                "import '{module}' was not resolved before codegen (imports must be at top level)"
            )),
            Statement::FromImport { module, .. } => self.err(format!(
                "from-import '{module}' was not resolved before codegen (imports must be at top level)"
            )),
            Statement::Try { .. } => {
                self.err("try/except/finally is not supported by the native compiler yet")
            }
            Statement::Raise { .. } => {
                self.err("raise is not supported by the native compiler yet")
            }
        }
    }

    /// Emit an owned read of a variable slot, honouring the reference
    /// environment model: an unassigned local falls back to a same-named
    /// global, and an unassigned variable with no value raises at runtime.
    fn emit_var_read(&mut self, name: &str, out: &mut String) -> CodegenResult<String> {
        let local_slot = if !self.top_level_scope && self.local_names.contains(name) {
            self.vars.get(name).cloned()
        } else {
            None
        };
        if let Some(slot) = local_slot {
            if let Some(gsym) = self.global_symbols.get(name).cloned() {
                let lv = self.next_temp();
                writeln!(out, "  {lv} = load %Value, %Value* %{slot}").unwrap();
                let ltag = self.next_temp();
                writeln!(out, "  {ltag} = extractvalue %Value {lv}, 0").unwrap();
                let is_unset = self.next_temp();
                writeln!(out, "  {is_unset} = icmp eq i8 {ltag}, 11").unwrap();
                let fallback = self.next_label();
                let use_local = self.next_label();
                let merge = self.next_label();
                self.terminate(
                    out,
                    &format!("br i1 {is_unset}, label %{fallback}, label %{use_local}"),
                );
                self.emit_label(out, &fallback);
                let gv = self.next_temp();
                writeln!(out, "  {gv} = load %Value, %Value* @{gsym}").unwrap();
                self.emit_retain(out, &gv);
                self.terminate(out, &format!("br label %{merge}"));
                self.emit_label(out, &use_local);
                self.emit_retain(out, &lv);
                self.terminate(out, &format!("br label %{merge}"));
                self.emit_label(out, &merge);
                let res = self.next_temp();
                writeln!(
                    out,
                    "  {res} = phi %Value [ {gv}, %{fallback} ], [ {lv}, %{use_local} ]"
                )
                .unwrap();
                return Ok(res);
            }
            return Ok(self.emit_checked_slot_load(out, &format!("%{slot}")));
        }
        if let Some(gsym) = self.global_symbols.get(name).cloned() {
            return Ok(self.emit_checked_slot_load(out, &format!("@{gsym}")));
        }
        // If the name is a known function, it cannot be used as a value
        // (first-class functions are deferred).
        if self.functions.contains_key(name) {
            return Err(Diagnostic::error(
                format!("first-class functions are not supported: '{name}'"),
                Location::unknown(),
            ));
        }
        Err(Diagnostic::error(
            format!("undefined variable '{name}'"),
            Location::unknown(),
        ))
    }

    fn emit_checked_slot_load(&mut self, out: &mut String, ptr: &str) -> String {
        let v = self.next_temp();
        writeln!(out, "  {v} = load %Value, %Value* {ptr}").unwrap();
        let tag = self.next_temp();
        writeln!(out, "  {tag} = extractvalue %Value {v}, 0").unwrap();
        let is_unset = self.next_temp();
        writeln!(out, "  {is_unset} = icmp eq i8 {tag}, 11").unwrap();
        let fail_lbl = self.next_label();
        let ok_lbl = self.next_label();
        self.terminate(
            out,
            &format!("br i1 {is_unset}, label %{fail_lbl}, label %{ok_lbl}"),
        );
        self.emit_label(out, &fail_lbl);
        writeln!(out, "  call void @lip_unset_fail()").unwrap();
        self.terminate(out, "unreachable");
        self.emit_label(out, &ok_lbl);
        self.emit_retain(out, &v);
        v
    }

    fn emit_truthy(&mut self, out: &mut String, val: &str) -> String {
        let wrap = self.make_wrapper(out, val);
        let ct = self.next_temp();
        writeln!(out, "  {ct} = call i32 @lip_is_truthy(i8* {wrap})").unwrap();
        writeln!(out, "  call void @lip_release(i8* {wrap})").unwrap();
        let cond = self.next_temp();
        writeln!(out, "  {cond} = icmp ne i32 {ct}, 0").unwrap();
        self.emit_release(out, val);
        cond
    }

    fn emit_if(
        &mut self,
        branches: &[(Expr, Vec<Statement>)],
        orelse: &Option<Vec<Statement>>,
        out: &mut String,
    ) -> CodegenResult<()> {
        let merge = self.next_label();
        let before = self.snapshot_types();
        let mut results: Vec<HashMap<String, LipType>> = Vec::new();
        let mut any_reached = false;
        for (cond, body) in branches {
            // Each condition is evaluated with the types from before the
            // whole if/elif chain, not with types left over from the previous
            // branch body.
            self.var_types = before.clone();
            let then_lbl = self.next_label();
            let false_lbl = self.next_label();
            let cond_val = self.emit_expr(cond, out)?;
            let cond_bool = self.emit_truthy(out, &cond_val);
            self.terminate(
                out,
                &format!("br i1 {cond_bool}, label %{then_lbl}, label %{false_lbl}"),
            );
            self.var_types = before.clone();
            self.emit_label(out, &then_lbl);
            for s in body {
                self.emit_stmt(s, out)?;
            }
            results.push(self.snapshot_types());
            if !self.block_terminated {
                self.terminate(out, &format!("br label %{merge}"));
                any_reached = true;
            }
            self.emit_label(out, &false_lbl);
        }
        self.var_types = before.clone();
        if let Some(body) = orelse {
            for s in body {
                self.emit_stmt(s, out)?;
            }
            results.push(self.snapshot_types());
            if !self.block_terminated {
                self.terminate(out, &format!("br label %{merge}"));
                any_reached = true;
            }
        } else {
            results.push(before.clone());
            if !self.block_terminated {
                self.terminate(out, &format!("br label %{merge}"));
                any_reached = true;
            }
        }
        self.var_types = Self::merge_type_maps(&results);
        if any_reached {
            self.emit_label(out, &merge);
        } else {
            self.block_terminated = true;
        }
        Ok(())
    }

    fn collect_assigned_vars(stmts: &[Statement], out: &mut HashSet<String>) {
        fn walk(stmt: &Statement, out: &mut HashSet<String>) {
            match stmt {
                Statement::Assign {
                    target: AssignTarget::Var(name),
                    ..
                } => {
                    out.insert(name.clone());
                }
                Statement::If { branches, orelse } => {
                    for (_, body) in branches {
                        for s in body {
                            walk(s, out);
                        }
                    }
                    if let Some(body) = orelse {
                        for s in body {
                            walk(s, out);
                        }
                    }
                }
                Statement::While { body, .. } => {
                    for s in body {
                        walk(s, out);
                    }
                }
                Statement::For { target, body, .. } => {
                    out.insert(target.clone());
                    for s in body {
                        walk(s, out);
                    }
                }
                Statement::Try {
                    body,
                    handlers,
                    orelse,
                    finally,
                } => {
                    for s in body {
                        walk(s, out);
                    }
                    for (_, var, b) in handlers {
                        if let Some(v) = var {
                            out.insert(v.clone());
                        }
                        for s in b {
                            walk(s, out);
                        }
                    }
                    if let Some(b) = orelse {
                        for s in b {
                            walk(s, out);
                        }
                    }
                    if let Some(b) = finally {
                        for s in b {
                            walk(s, out);
                        }
                    }
                }
                _ => {}
            }
        }
        for s in stmts {
            walk(s, out);
        }
    }

    fn is_range_call(expr: &Expr) -> bool {
        matches!(expr, Expr::Call { func, .. } if matches!(&**func, Expr::Var(n) if n == "range"))
    }

    fn range_value_type(&self, expr: &Expr) -> LipType {
        // Check if this is a range(...) call and determine the value type from arguments
        if let Expr::Call { func, args } = expr {
            if let Expr::Var(name) = func.as_ref() {
                if name == "range" {
                    if !args.is_empty() {
                        // Determine the type from the first argument
                        return self.expr_type(&args[0]);
                    }
                }
            }
        }
        LipType::Unknown
    }

    fn emit_while(
        &mut self,
        condition: &Expr,
        body: &[Statement],
        out: &mut String,
    ) -> CodegenResult<()> {
        let before_loop = self.snapshot_types();
        // Variables assigned inside a loop can change type between iterations,
        // so their statically tracked type is not valid at the loop head.
        let mut assigned = HashSet::new();
        Self::collect_assigned_vars(body, &mut assigned);
        for name in &assigned {
            self.var_types.insert(name.clone(), LipType::Unknown);
        }
        let loop_lbl = self.next_label();
        let body_lbl = self.next_label();
        let exit_lbl = self.next_label();
        self.terminate(out, &format!("br label %{loop_lbl}"));
        self.emit_label(out, &loop_lbl);
        let cond_val = self.emit_expr(condition, out)?;
        let cond_bool = self.emit_truthy(out, &cond_val);
        self.terminate(
            out,
            &format!("br i1 {cond_bool}, label %{body_lbl}, label %{exit_lbl}"),
        );
        self.var_types = before_loop.clone();
        for name in &assigned {
            self.var_types.insert(name.clone(), LipType::Unknown);
        }
        self.emit_label(out, &body_lbl);
        self.loop_stack.push((loop_lbl.clone(), exit_lbl.clone()));
        for s in body {
            self.emit_stmt(s, out)?;
        }
        self.loop_stack.pop();
        let after_body = self.snapshot_types();
        if !self.block_terminated {
            self.terminate(out, &format!("br label %{loop_lbl}"));
        }
        self.emit_label(out, &exit_lbl);
        let mut after = Self::merge_type_maps(&[before_loop, after_body]);
        // Break paths can bypass the end-of-body state, so any variable
        // assigned in the loop is conservatively unknown after the loop.
        for name in &assigned {
            after.insert(name.clone(), LipType::Unknown);
        }
        self.var_types = after;
        Ok(())
    }

    fn emit_for(
        &mut self,
        target: &str,
        iterable: &Expr,
        body: &[Statement],
        out: &mut String,
    ) -> CodegenResult<()> {
        let iter_val = self.emit_expr(iterable, out)?;
                let iter_slot = self.reserve_cleanup_slot();
        writeln!(out, "  store %Value {iter_val}, %Value* %{iter_slot}").unwrap();
        let len_slot = self.reserve_i64_slot();
        let idx_slot = self.reserve_i64_slot();
        // Compute len(iterable)
        let wrap = self.make_wrapper(out, &iter_val);
        let len_w = self.next_temp();
        writeln!(out, "  {len_w} = call i8* @lip_len(i8* {wrap})").unwrap();
        let len_payload = self.next_temp();
        writeln!(
            out,
            "  {len_payload} = call i64 @lip_value_extract_payload(i8* {len_w})"
        )
        .unwrap();
        writeln!(out, "  call void @lip_release(i8* {len_w})").unwrap();
        writeln!(out, "  call void @lip_release(i8* {wrap})").unwrap();
        // The iterable reference stored in the slot is released at loop exit.
        writeln!(out, "  store i64 0, i64* %{idx_slot}").unwrap();
        writeln!(out, "  store i64 {len_payload}, i64* %{len_slot}").unwrap();

        let before_loop = self.snapshot_types();
        let mut assigned = HashSet::new();
        Self::collect_assigned_vars(body, &mut assigned);
        let _range_iter = Self::is_range_call(iterable);
        let range_ty = self.range_value_type(iterable);
        let loop_lbl = self.next_label();
        let body_lbl = self.next_label();
        let inc_lbl = self.next_label();
        let exit_lbl = self.next_label();
        self.terminate(out, &format!("br label %{loop_lbl}"));
        self.emit_label(out, &loop_lbl);
        let idx = self.next_temp();
        let len = self.next_temp();
        let cmp = self.next_temp();
        writeln!(out, "  {idx} = load i64, i64* %{idx_slot}").unwrap();
        writeln!(out, "  {len} = load i64, i64* %{len_slot}").unwrap();
        writeln!(out, "  {cmp} = icmp slt i64 {idx}, {len}").unwrap();
        self.terminate(
            out,
            &format!("br i1 {cmp}, label %{body_lbl}, label %{exit_lbl}"),
        );
        self.emit_label(out, &body_lbl);
        self.var_types = before_loop.clone();
        for name in &assigned {
            self.var_types.insert(name.clone(), LipType::Unknown);
        }
        // Assign the current iteration value to the loop target.
        let iter_cur = self.next_temp();
        writeln!(out, "  {iter_cur} = load %Value, %Value* %{iter_slot}").unwrap();
        let itw = self.make_wrapper(out, &iter_cur);
        let iv = self.emit_value_int_bits(out, &idx);
        let iw = self.make_wrapper(out, &iv);
        let item_w = self.next_temp();
        writeln!(out, "  {item_w} = call i8* @lip_index(i8* {itw}, i8* {iw})").unwrap();
        writeln!(out, "  call void @lip_release(i8* {iw})").unwrap();
        writeln!(out, "  call void @lip_release(i8* {itw})").unwrap();
        let item = self.extract_wrapper_result(out, &item_w);
        let storage = self.var_storage(target).ok_or_else(|| {
            Diagnostic::error(
                format!("undefined loop variable '{target}'"),
                Location::unknown(),
            )
        })?;
        let ptr = match &storage {
            Storage::Local(slot) => format!("%{slot}"),
            Storage::Global(sym) => format!("@{sym}"),
        };
        let old = self.next_temp();
        writeln!(out, "  {old} = load %Value, %Value* {ptr}").unwrap();
        self.emit_release(out, &old);
        writeln!(out, "  store %Value {item}, %Value* {ptr}").unwrap();
        // Set the variable type based on the range value type
        if range_ty == LipType::Int {
            self.set_var_type(target, LipType::Int);
        } else if range_ty == LipType::Decimal {
            self.set_var_type(target, LipType::Decimal);
        } else {
            self.set_var_type(target, LipType::Unknown);
        }

        self.loop_stack.push((inc_lbl.clone(), exit_lbl.clone()));
        for s in body {
            self.emit_stmt(s, out)?;
        }
        self.loop_stack.pop();
        let after_body = self.snapshot_types();
        if !self.block_terminated {
            self.terminate(out, &format!("br label %{inc_lbl}"));
        }
        self.emit_label(out, &inc_lbl);
        let cur_idx = self.next_temp();
        let next_idx = self.next_temp();
        writeln!(out, "  {cur_idx} = load i64, i64* %{idx_slot}").unwrap();
        writeln!(out, "  {next_idx} = add i64 {cur_idx}, 1").unwrap();
        writeln!(out, "  store i64 {next_idx}, i64* %{idx_slot}").unwrap();
        self.terminate(out, &format!("br label %{loop_lbl}"));
        self.emit_label(out, &exit_lbl);
        // Release the held iterable reference and clear the slot so later
        // function-exit cleanup (or loop re-entry) cannot double-release it.
        let iter_end = self.next_temp();
        writeln!(out, "  {iter_end} = load %Value, %Value* %{iter_slot}").unwrap();
        self.emit_release(out, &iter_end);
        let clear = self.emit_value_const(out, 3, 0);
        writeln!(out, "  store %Value {clear}, %Value* %{iter_slot}").unwrap();
        let mut after = Self::merge_type_maps(&[before_loop, after_body]);
        for name in &assigned {
            after.insert(name.clone(), LipType::Unknown);
        }
        after.insert(target.to_string(), LipType::Unknown);
        self.var_types = after;
        Ok(())
    }

    fn emit_local_cleanup(&mut self, out: &mut String) {
        let mut slots = self.local_slots.clone();
        slots.extend(self.extra_slots.iter().cloned());
        for slot in slots {
            let v = self.next_temp();
            writeln!(out, "  {v} = load %Value, %Value* %{slot}").unwrap();
            self.emit_release(out, &v);
        }
    }

    fn emit_global_cleanup(&mut self, out: &mut String) {
        let globals: Vec<String> = self.globals.iter().map(|(_, sym)| sym.clone()).collect();
        for sym in globals {
            let v = self.next_temp();
            writeln!(out, "  {v} = load %Value, %Value* @{sym}").unwrap();
            self.emit_release(out, &v);
        }
    }

    // ---- Pre-scans ----

    fn collect_globals_from_stmt(stmt: &Statement, out: &mut HashSet<String>) {
        match stmt {
            Statement::Assign {
                target: AssignTarget::Var(name),
                ..
            } => {
                out.insert(name.clone());
            }
            Statement::For { target, body, .. } => {
                out.insert(target.clone());
                for s in body {
                    Self::collect_globals_from_stmt(s, out);
                }
            }
            Statement::If { branches, orelse } => {
                for (_, body) in branches {
                    for s in body {
                        Self::collect_globals_from_stmt(s, out);
                    }
                }
                if let Some(body) = orelse {
                    for s in body {
                        Self::collect_globals_from_stmt(s, out);
                    }
                }
            }
            Statement::While { body, .. } => {
                for s in body {
                    Self::collect_globals_from_stmt(s, out);
                }
            }
            Statement::Try {
                body,
                handlers,
                orelse,
                finally,
            } => {
                for s in body {
                    Self::collect_globals_from_stmt(s, out);
                }
                for (_, _, b) in handlers {
                    for s in b {
                        Self::collect_globals_from_stmt(s, out);
                    }
                }
                if let Some(b) = orelse {
                    for s in b {
                        Self::collect_globals_from_stmt(s, out);
                    }
                }
                if let Some(b) = finally {
                    for s in b {
                        Self::collect_globals_from_stmt(s, out);
                    }
                }
            }
            Statement::FuncDef { body, .. } => {
                // Assignments inside functions are local; only `global` names
                // refer to module globals.
                for s in body {
                    Self::collect_global_decls(s, out);
                }
            }
            _ => {}
        }
    }

    fn collect_global_decls(stmt: &Statement, out: &mut HashSet<String>) {
        match stmt {
            Statement::Global { names } => {
                for n in names {
                    out.insert(n.clone());
                }
            }
            Statement::If { branches, orelse } => {
                for (_, body) in branches {
                    for s in body {
                        Self::collect_global_decls(s, out);
                    }
                }
                if let Some(body) = orelse {
                    for s in body {
                        Self::collect_global_decls(s, out);
                    }
                }
            }
            Statement::While { body, .. } | Statement::For { body, .. } => {
                for s in body {
                    Self::collect_global_decls(s, out);
                }
            }
            Statement::Try {
                body,
                handlers,
                orelse,
                finally,
            } => {
                for s in body {
                    Self::collect_global_decls(s, out);
                }
                for (_, _, b) in handlers {
                    for s in b {
                        Self::collect_global_decls(s, out);
                    }
                }
                if let Some(b) = orelse {
                    for s in b {
                        Self::collect_global_decls(s, out);
                    }
                }
                if let Some(b) = finally {
                    for s in b {
                        Self::collect_global_decls(s, out);
                    }
                }
            }
            _ => {}
        }
    }

    fn collect_local_decls(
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
                    Self::collect_local_decls(body, out, global_decls);
                }
                Statement::If { branches, orelse } => {
                    for (_, body) in branches {
                        Self::collect_local_decls(body, out, global_decls);
                    }
                    if let Some(body) = orelse {
                        Self::collect_local_decls(body, out, global_decls);
                    }
                }
                Statement::While { body, .. } => {
                    Self::collect_local_decls(body, out, global_decls);
                }
                Statement::Try {
                    body,
                    handlers,
                    orelse,
                    finally,
                } => {
                    Self::collect_local_decls(body, out, global_decls);
                    for (_, var, b) in handlers {
                        if let Some(v) = var {
                            if !global_decls.contains(v) {
                                out.insert(v.clone());
                            }
                        }
                        Self::collect_local_decls(b, out, global_decls);
                    }
                    if let Some(b) = orelse {
                        Self::collect_local_decls(b, out, global_decls);
                    }
                    if let Some(b) = finally {
                        Self::collect_local_decls(b, out, global_decls);
                    }
                }
                Statement::FuncDef { .. } => {}
                _ => {}
            }
        }
    }

    fn collect_global_decls_from_stmts(stmts: &[Statement]) -> HashSet<String> {
        let mut out = HashSet::new();
        for s in stmts {
            Self::collect_global_decls(s, &mut out);
        }
        out
    }

    // ---- Function generation ----

    fn generate_function(&mut self, sig: &FuncSig, body: &[Statement]) -> CodegenResult<()> {
        let name = sig.name.clone();
        let is_init = name.starts_with("__module_init_");
        let saved_vars = std::mem::take(&mut self.vars);
        let saved_locals = std::mem::take(&mut self.local_names);
        let saved_slots = std::mem::take(&mut self.local_slots);
        let saved_extra_slots = std::mem::take(&mut self.extra_slots);
        let saved_types = std::mem::take(&mut self.var_types);
        let saved_prologue = std::mem::take(&mut self.prologue);
        let saved_terminated = self.block_terminated;
        let saved_loops = std::mem::take(&mut self.loop_stack);
        let saved_func = self.current_func.take();
        let saved_top = self.top_level_scope;

        self.current_func = Some(name.clone());
        self.top_level_scope = is_init;
        self.block_terminated = false;
        self.loop_stack.clear();
        self.prologue.clear();

        let params_decl = sig
            .params
            .iter()
            .enumerate()
            .map(|(i, _)| format!("%Value %arg{i}"))
            .collect::<Vec<_>>()
            .join(", ");

        if !is_init {
            let global_decls = Self::collect_global_decls_from_stmts(body);
            let mut locals: HashSet<String> = HashSet::new();
            for p in &sig.params {
                if !global_decls.contains(p) {
                    locals.insert(p.clone());
                }
            }
            Self::collect_local_decls(body, &mut locals, &global_decls);
            let mut names: Vec<String> = locals.iter().cloned().collect();
            names.sort();
            for n in names {
                let slot = self.reserve_slot();
                self.vars.insert(n.clone(), slot.clone());
                self.local_names.insert(n);
                self.local_slots.push(slot.clone());
                let t1 = self.next_temp();
                let t2 = self.next_temp();
                writeln!(self.prologue, "  {t1} = insertvalue %Value undef, i8 11, 0").unwrap();
                writeln!(self.prologue, "  {t2} = insertvalue %Value {t1}, i64 0, 1").unwrap();
                writeln!(self.prologue, "  store %Value {t2}, %Value* %{slot}").unwrap();
            }
            for (i, p) in sig.params.iter().enumerate() {
                if let Some(slot) = self.vars.get(p).cloned() {
                    writeln!(self.prologue, "  store %Value %arg{i}, %Value* %{slot}").unwrap();
                }
            }
        }

        let mut body_ir = String::new();
        for s in body {
            self.emit_stmt(s, &mut body_ir)?;
        }
        if !self.block_terminated {
            let none = self.emit_value_const(&mut body_ir, 3, 0);
            if !is_init {
                self.emit_local_cleanup(&mut body_ir);
            }
            self.terminate(&mut body_ir, &format!("ret %Value {none}"));
        }

        let mut fn_ir = String::new();
        writeln!(fn_ir, "define %Value @{name}({params_decl}) {{").unwrap();
        writeln!(fn_ir, "entry:").unwrap();
        fn_ir.push_str(&self.prologue);
        fn_ir.push_str(&body_ir);
        writeln!(fn_ir, "}}").unwrap();
        self.emitted_functions.push(fn_ir);

        self.vars = saved_vars;
        self.local_names = saved_locals;
        self.local_slots = saved_slots;
        self.extra_slots = saved_extra_slots;
        self.var_types = saved_types;
        self.prologue = saved_prologue;
        self.block_terminated = saved_terminated;
        self.loop_stack = saved_loops;
        self.current_func = saved_func;
        self.top_level_scope = saved_top;
        Ok(())
    }

    fn allocate_global(&mut self, name: &str) -> String {
        if let Some(sym) = self.global_symbols.get(name) {
            return sym.clone();
        }
        let clean: String = name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let sym = format!("g_{clean}_{}", self.globals.len());
        self.global_symbols.insert(name.to_string(), sym.clone());
        self.globals.push((name.to_string(), sym.clone()));
        sym
    }

    pub fn finish(mut self, program: &Program) -> CodegenResult<String> {
        // 1. Collect top-level function signatures (only top-level FuncDefs).
        let mut func_bodies: Vec<(FuncSig, Vec<Statement>)> = Vec::new();
        for stmt in &program.statements {
            match stmt {
                Statement::FuncDef {
                    name,
                    params,
                    defaults,
                    body,
                } => {
                    if self.functions.contains_key(name) {
                        return self.err(format!("duplicate function definition '{name}'"));
                    }
                    let sig = FuncSig {
                        name: name.clone(),
                        params: params.clone(),
                        defaults: defaults.clone(),
                    };
                    self.functions.insert(name.clone(), sig.clone());
                    self.function_order.push(name.clone());
                    func_bodies.push((sig, body.clone()));
                }
                _ => {}
            }
        }

        // 2. Collect module globals from top-level assignments and global declarations.
        let mut global_names: HashSet<String> = HashSet::new();
        for stmt in &program.statements {
            Self::collect_globals_from_stmt(stmt, &mut global_names);
        }
        // Module init functions (generated by the import resolver) assign
        // directly to module globals.
        for (sig, body) in &func_bodies {
            if sig.name.starts_with("__module_init_") {
                for s in body {
                    Self::collect_globals_from_stmt(s, &mut global_names);
                }
            }
        }
        let mut sorted_globals: Vec<String> = global_names.into_iter().collect();
        sorted_globals.sort();
        for name in sorted_globals {
            self.allocate_global(&name);
        }

        // 3. Emit all functions.
        for (sig, body) in &func_bodies {
            self.generate_function(sig, body)?;
        }

        // 4. Emit main body.
        self.vars.clear();
        self.local_names.clear();
        self.local_slots.clear();
        self.var_types.clear();
        self.prologue.clear();
        self.block_terminated = false;
        self.loop_stack.clear();
        self.current_func = None;
        self.top_level_scope = true;
        let mut main_ir = String::new();
        for stmt in &program.statements {
            if matches!(stmt, Statement::FuncDef { .. }) {
                continue;
            }
            self.emit_stmt(stmt, &mut main_ir)?;
        }
        if !self.block_terminated {
            self.emit_local_cleanup(&mut main_ir);
            self.emit_global_cleanup(&mut main_ir);
            self.terminate(&mut main_ir, "ret i32 0");
        }

        // 5. Assemble module.
        let mut ir = String::new();
        ir.push_str("; Module: main\n");
        ir.push_str(VALUE_TYPE_DEF);
        ir.push_str("\n\n");
        for line in RUNTIME_DECLS {
            ir.push_str(line);
            ir.push('\n');
        }
        ir.push('\n');
        for line in &self.string_consts {
            ir.push_str(line);
            ir.push('\n');
        }
        for (_, sym) in &self.globals {
            writeln!(ir, "@{sym} = internal global %Value {{ i8 11, i64 0 }}").unwrap();
        }
        ir.push('\n');
        for func in &self.emitted_functions {
            ir.push_str(func);
            ir.push('\n');
        }
        writeln!(ir, "define i32 @main() {{").unwrap();
        writeln!(ir, "entry:").unwrap();
        ir.push_str(&self.prologue);
        ir.push_str(&main_ir);
        writeln!(ir, "}}").unwrap();
        Ok(ir)
    }
}

#[derive(Clone, Copy)]
enum CollectionKind {
    List,
    Tuple,
    Set,
}
