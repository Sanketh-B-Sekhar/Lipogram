//! LLVM code generation for Lipogram.
//! Generates LLVM IR assembly text calling a Rust runtime via C ABI.
//! Dynamic Lipogram values are represented as { i8, i64 } structs (tag + payload)
//! passed BY VALUE in LLVM IR.
//!
//! Type tracking enables fast paths:
//!   - Integer arithmetic: native `add i64`, `sub i64`, `mul i64`
//!   - Decimal arithmetic: native `fadd double`, `fsub double`, `fmul double`
//!   - Comparisons: native `icmp`, `fcmp`
//!   - Mixed Int/Decimal: native with sitofp promotion
//!   - Unknown/mixed types: fall back to C ABI runtime calls with runtime type guards

use crate::ast::{AssignTarget, BinOp, Expr, Program, Statement, UnaryOp};
use crate::diagnostics::{Diagnostic, Location};
use std::collections::HashSet;
use std::fmt::Write;

pub type CodegenResult<T> = std::result::Result<T, Diagnostic>;

/// LLVM type representation for tracking variable types.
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
    #[allow(dead_code)]
    fn tag_value(self) -> i64 {
        match self {
            LipType::Int => 0,
            LipType::Decimal => 1,
            LipType::Bool => 2,
            LipType::None => 3,
            LipType::String => 4,
            LipType::Unknown => 255,
        }
    }

    fn combine(self, other: LipType, op: BinOp) -> LipType {
        match (self, other) {
            (LipType::Int, LipType::Int) => match op {
                BinOp::Div => LipType::Decimal,
                _ => LipType::Int,
            },
            (LipType::Decimal, LipType::Decimal) => LipType::Decimal,
            (LipType::Int, LipType::Decimal) | (LipType::Decimal, LipType::Int) => LipType::Decimal,
            (LipType::Bool, LipType::Bool) => match op {
                BinOp::And | BinOp::Or | BinOp::Eq | BinOp::Ne => LipType::Bool,
                _ => LipType::Unknown,
            },
            (LipType::String, LipType::String) => match op {
                BinOp::Add => LipType::String,
                BinOp::Eq | BinOp::Ne => LipType::Bool,
                _ => LipType::Unknown,
            },
            (a, b)
                if matches!(
                    op,
                    BinOp::Eq | BinOp::Ne | BinOp::Gt | BinOp::Lt | BinOp::Ge | BinOp::Le
                ) =>
            {
                match (a, b) {
                    (LipType::Int, LipType::Int)
                    | (LipType::Decimal, LipType::Decimal)
                    | (LipType::Int, LipType::Decimal)
                    | (LipType::Decimal, LipType::Int)
                    | (LipType::Bool, LipType::Bool)
                    | (LipType::String, LipType::String) => LipType::Bool,
                    _ => LipType::Unknown,
                }
            }
            _ => LipType::Unknown,
        }
    }
}

const VALUE_TYPE_DEF: &str = "%Value = type { i8, i64 }";

const RT_VALUE_INT: &str = "lip_value_int";
const RT_VALUE_DECIMAL: &str = "lip_value_decimal";
const RT_VALUE_BOOL: &str = "lip_value_bool";
const RT_VALUE_NONE: &str = "lip_value_none";
const RT_VALUE_STRING: &str = "lip_value_string";
const RT_VALUE_FROM_STRUCT: &str = "lip_value_from_struct";
const RT_VALUE_EXTRACT_TAG: &str = "lip_value_extract_tag";
const RT_VALUE_EXTRACT_PAYLOAD: &str = "lip_value_extract_payload";
const RT_ADD: &str = "lip_add";
const RT_SUB: &str = "lip_sub";
const RT_MUL: &str = "lip_mul";
const RT_DIV: &str = "lip_div";
const RT_MOD: &str = "lip_mod";
const RT_POW: &str = "lip_pow";
const RT_EQ: &str = "lip_eq";
const RT_NE: &str = "lip_ne";
const RT_LT: &str = "lip_lt";
const RT_LE: &str = "lip_le";
const RT_GT: &str = "lip_gt";
const RT_GE: &str = "lip_ge";
const RT_AND: &str = "lip_and";
const RT_OR: &str = "lip_or";
const RT_NOT: &str = "lip_not";
const RT_NEG: &str = "lip_neg";
const RT_IS_TRUTHY: &str = "lip_is_truthy";
const RT_PRINT: &str = "lip_print";
const RT_PRINTLN: &str = "lip_println";
const RT_LEN: &str = "lip_len";
const RT_RETAIN: &str = "lip_retain";
const RT_RELEASE: &str = "lip_release";

pub struct Codegen {
    lines: Vec<String>,
    vars: std::collections::HashMap<String, String>,
    vars_allocated: HashSet<String>,
    vars_initialized: HashSet<String>,
    vars_types: std::collections::HashMap<String, LipType>,
    vars_unstable: HashSet<String>,
    temp_counter: usize,
    slot_counter: usize,
    label_counter: usize,
    block_terminated: bool,
    strings: Vec<(String, String)>,
    current_func: Option<String>,
    declared_functions: Vec<(String, Vec<LipType>)>,
    emitted_functions: Vec<String>,
}

impl Codegen {
    pub fn new(module_name: &str) -> Self {
        let mut lines = Vec::new();
        lines.push(format!("; Module: {module_name}"));
        lines.push(VALUE_TYPE_DEF.to_string());
        lines.push(String::new());
        lines.push(format!("declare i8* @{RT_VALUE_INT}(i64)"));
        lines.push(format!("declare i8* @{RT_VALUE_DECIMAL}(double)"));
        lines.push(format!("declare i8* @{RT_VALUE_BOOL}(i1)"));
        lines.push(format!("declare i8* @{RT_VALUE_NONE}()"));
        lines.push(format!("declare i8* @{RT_VALUE_STRING}(i8*)"));
        lines.push(format!("declare i8* @{RT_VALUE_FROM_STRUCT}(i8, i64)"));
        lines.push(format!("declare i8 @{RT_VALUE_EXTRACT_TAG}(i8*)"));
        lines.push(format!("declare i64 @{RT_VALUE_EXTRACT_PAYLOAD}(i8*)"));
        lines.push(format!("declare i8* @{RT_ADD}(i8*, i8*)"));
        lines.push(format!("declare i8* @{RT_SUB}(i8*, i8*)"));
        lines.push(format!("declare i8* @{RT_MUL}(i8*, i8*)"));
        lines.push(format!("declare i8* @{RT_DIV}(i8*, i8*)"));
        lines.push(format!("declare i8* @{RT_MOD}(i8*, i8*)"));
        lines.push(format!("declare i8* @{RT_POW}(i8*, i8*)"));
        lines.push(format!("declare i8* @{RT_EQ}(i8*, i8*)"));
        lines.push(format!("declare i8* @{RT_NE}(i8*, i8*)"));
        lines.push(format!("declare i8* @{RT_LT}(i8*, i8*)"));
        lines.push(format!("declare i8* @{RT_LE}(i8*, i8*)"));
        lines.push(format!("declare i8* @{RT_GT}(i8*, i8*)"));
        lines.push(format!("declare i8* @{RT_GE}(i8*, i8*)"));
        lines.push(format!("declare i8* @{RT_AND}(i8*, i8*)"));
        lines.push(format!("declare i8* @{RT_OR}(i8*, i8*)"));
        lines.push(format!("declare i8* @{RT_NOT}(i8*)"));
        lines.push(format!("declare i8* @{RT_NEG}(i8*)"));
        lines.push(format!("declare i32 @{RT_IS_TRUTHY}(i8*)"));
        lines.push(format!("declare void @{RT_PRINT}(i8*)"));
        lines.push(format!("declare void @{RT_PRINTLN}()"));
        lines.push(format!("declare i8* @{RT_LEN}(i8*)"));
        lines.push(format!("declare void @{RT_RETAIN}(i8*)"));
        lines.push(format!("declare void @{RT_RELEASE}(i8*)"));
        lines.push(String::new());

        Self {
            lines,
            vars: std::collections::HashMap::new(),
            vars_allocated: HashSet::new(),
            vars_initialized: HashSet::new(),
            vars_types: std::collections::HashMap::new(),
            vars_unstable: HashSet::new(),
            temp_counter: 0,
            slot_counter: 0,
            label_counter: 0,
            block_terminated: false,
            strings: Vec::new(),
            current_func: None,
            declared_functions: Vec::new(),
            emitted_functions: Vec::new(),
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

    fn emit_terminator(&mut self, inst: &str) -> String {
        self.block_terminated = true;
        format!("  {inst}\n")
    }

    fn emit_label(&mut self, name: &str) -> String {
        let mut out = String::new();
        if !self.block_terminated {
            out.push_str(&format!("  br label %{name}\n"));
        }
        out.push_str(&format!("{name}:\n"));
        self.block_terminated = false;
        out
    }

    fn add_string(&mut self, s: &str) -> String {
        let name = format!(".str{}", self.strings.len() + 1);
        let len = s.len() + 1;
        let escaped = s
            .replace('\\', "\\\\")
            .replace('\n', "\\0A")
            .replace('\t', "\\09")
            .replace('"', "\\22");
        self.lines.push(format!(
            "{name} = private constant [{len} x i8] c\"{escaped}\\00\"",
            name = name,
            len = len,
            escaped = escaped
        ));
        self.strings.push((name.clone(), s.to_string()));
        name
    }

    fn expr_type(&self, expr: &Expr) -> LipType {
        match expr {
            Expr::Int(_) => LipType::Int,
            Expr::Decimal(_) => LipType::Decimal,
            Expr::Bool(_) => LipType::Bool,
            Expr::None => LipType::None,
            Expr::String(_) => LipType::String,
            Expr::Var(name) => self
                .vars_types
                .get(name)
                .copied()
                .unwrap_or(LipType::Unknown),
            Expr::BinOp { op, left, right } => {
                let lt = self.expr_type(left);
                let rt = self.expr_type(right);
                LipType::combine(lt, rt, *op)
            }
            _ => LipType::Unknown,
        }
    }

    fn operand_is_stable(&self, expr: &Expr) -> bool {
        match expr {
            Expr::Int(_) | Expr::Decimal(_) | Expr::Bool(_) | Expr::None | Expr::String(_) => true,
            Expr::Var(name) => !self.vars_unstable.contains(name),
            _ => false,
        }
    }

    /// Check if a for loop can use a native i64 counter instead of %Value.
    /// Safe when the loop variable is only used in integer arithmetic
    /// and is not reassigned to a non-integer type inside the body.
    fn can_use_native_loop_counter(&self, body: &[Statement]) -> bool {
        // Conservative check: only enable if no assignments inside the body
        // that could change the loop variable's type
        for stmt in body {
            match stmt {
                Statement::Assign { target, .. } => {
                    match target {
                        AssignTarget::Var(_name) => {
                            // If the loop variable itself is reassigned, we can't use native counter
                            // because its type might change
                            // We don't know the target name here without checking vars map,
                            // so be conservative: any assignment inside body makes it unsafe
                            return false;
                        }
                        _ => return false,
                    }
                }
                _ => {}
            }
        }
        true
    }

    fn emit_expr(&mut self, expr: &Expr) -> CodegenResult<(String, String)> {
        let mut out = String::new();
        let result = match expr {
            Expr::Int(v) => {
                let t1 = self.next_temp();
                let t2 = self.next_temp();
                out.push_str(&format!(
                    "  {t1} = insertvalue %Value undef, i8 0, 0
"
                ));
                out.push_str(&format!(
                    "  {t2} = insertvalue %Value {t1}, i64 {v}, 1
"
                ));
                t2
            }
            Expr::Decimal(v) => {
                let t1 = self.next_temp();
                let t2 = self.next_temp();
                out.push_str(&format!(
                    "  {t1} = insertvalue %Value undef, i8 1, 0
"
                ));
                out.push_str(&format!(
                    "  {t2} = insertvalue %Value {t1}, i64 {}, 1
",
                    v.to_bits()
                ));
                t2
            }
            Expr::Bool(v) => {
                let b = if *v { 1 } else { 0 };
                let t1 = self.next_temp();
                let t2 = self.next_temp();
                out.push_str(&format!(
                    "  {t1} = insertvalue %Value undef, i8 2, 0
"
                ));
                out.push_str(&format!(
                    "  {t2} = insertvalue %Value {t1}, i64 {b}, 1
"
                ));
                t2
            }
            Expr::None => {
                let t1 = self.next_temp();
                let t2 = self.next_temp();
                out.push_str(&format!(
                    "  {t1} = insertvalue %Value undef, i8 3, 0
"
                ));
                out.push_str(&format!(
                    "  {t2} = insertvalue %Value {t1}, i64 0, 1
"
                ));
                t2
            }
            Expr::String(v) => {
                let gvar = self.add_string(v);
                let gep = self.next_temp();
                out.push_str(&format!(
                    "  {gep} = getelementptr [{len} x i8], [{len} x i8]* @{gvar}, i32 0, i32 0
",
                    len = v.len() + 1,
                    gvar = gvar
                ));
                let ptr_bits = self.next_temp();
                let t1 = self.next_temp();
                let t2 = self.next_temp();
                out.push_str(&format!(
                    "  {ptr_bits} = ptrtoint i8* {gep} to i64
"
                ));
                out.push_str(&format!(
                    "  {t1} = insertvalue %Value undef, i8 4, 0
"
                ));
                out.push_str(&format!(
                    "  {t2} = insertvalue %Value {t1}, i64 {ptr_bits}, 1
"
                ));
                t2
            }
            Expr::Var(name) => {
                let slot = self.vars.get(name).cloned().ok_or_else(|| {
                    Diagnostic::error(format!("undefined variable '{name}'"), Location::unknown())
                })?;
                let t = self.next_temp();
                out.push_str(&format!(
                    "  {t} = load %Value, %Value* %{slot}
"
                ));
                t
            }
            Expr::BinOp { left, op, right } => {
                match op {
                    BinOp::And => {
                        return self.emit_short_circuit_and(left, right);
                    }
                    BinOp::Or => {
                        return self.emit_short_circuit_or(left, right);
                    }
                    _ => {}
                }
                let (l_ir, l_var) = self.emit_expr(left)?;
                let (r_ir, r_var) = self.emit_expr(right)?;
                out.push_str(&l_ir);
                out.push_str(&r_ir);

                // Native fast paths - only when both operands are statically known
                // AND their types are stable (variables never reassigned)
                let lt = self.expr_type(left);
                let rt = self.expr_type(right);
                let left_stable = self.operand_is_stable(left);
                let right_stable = self.operand_is_stable(right);

                if left_stable && right_stable && lt == LipType::Int && rt == LipType::Int {
                    return self.emit_native_int_binop(*op, left, right, &mut out, &l_var, &r_var);
                }

                if left_stable && right_stable && lt == LipType::Decimal && rt == LipType::Decimal {
                    return self
                        .emit_native_decimal_binop(*op, left, right, &mut out, &l_var, &r_var);
                }

                if left_stable
                    && right_stable
                    && ((lt == LipType::Int && rt == LipType::Decimal)
                        || (lt == LipType::Decimal && rt == LipType::Int))
                {
                    return self.emit_native_mixed_binop(
                        *op, left, right, &mut out, &l_var, &r_var, lt, rt,
                    );
                }

                // Runtime type guard for unknown/unstable operand types
                return self.emit_runtime_guarded_binop(
                    *op, left, right, &mut out, &l_var, &r_var, lt, rt,
                );
            }
            Expr::UnaryOp { op, operand } => {
                let (ov_ir, ov_var) = self.emit_expr(operand)?;
                out.push_str(&ov_ir);

                // Native unary negation for known Int operand
                if *op == UnaryOp::Neg {
                    let ot = self.expr_type(operand);
                    if ot == LipType::Int && self.operand_is_stable(operand) {
                        let payload = self.next_temp();
                        let result = self.next_temp();
                        out.push_str(&format!("  {payload} = extractvalue %Value {ov_var}, 1\n"));
                        out.push_str(&format!("  {result} = sub i64 0, {payload}\n"));
                        let t1 = self.next_temp();
                        let t2 = self.next_temp();
                        out.push_str(&format!("  {t1} = insertvalue %Value undef, i8 0, 0\n"));
                        out.push_str(&format!(
                            "  {t2} = insertvalue %Value {t1}, i64 {result}, 1\n"
                        ));
                        return Ok((out.clone(), t2));
                    }
                    if ot == LipType::Decimal && self.operand_is_stable(operand) {
                        let payload = self.next_temp();
                        let dbl = self.next_temp();
                        let neg = self.next_temp();
                        out.push_str(&format!("  {payload} = extractvalue %Value {ov_var}, 1\n"));
                        out.push_str(&format!("  {dbl} = bitcast i64 {payload} to double\n"));
                        out.push_str(&format!("  {neg} = fneg double {dbl}\n"));
                        let neg_bits = self.next_temp();
                        out.push_str(&format!("  {neg_bits} = bitcast double {neg} to i64\n"));
                        let t1 = self.next_temp();
                        let t2 = self.next_temp();
                        out.push_str(&format!("  {t1} = insertvalue %Value undef, i8 1, 0\n"));
                        out.push_str(&format!(
                            "  {t2} = insertvalue %Value {t1}, i64 {neg_bits}, 1\n"
                        ));
                        return Ok((out.clone(), t2));
                    }
                }

                // Generic path: convert %Value to i8* for runtime call
                let t = self.next_temp();
                let rt = match op {
                    UnaryOp::Neg => RT_NEG,
                    UnaryOp::Not => RT_NOT,
                };
                out.push_str(&format!("  {t} = call i8* @{rt}(i8* {ov_var})\n"));
                t
            }

            Expr::Call { func, args } => match func.as_ref() {
                Expr::Var(name) if name == "print" => {
                    let mut vals = String::new();
                    for arg in args {
                        let (ir, val) = self.emit_expr(arg)?;
                        vals.push_str(&ir);
                        let p_tag = self.next_temp();
                        let p_payload = self.next_temp();
                        out.push_str(&format!("  {p_tag} = extractvalue %Value {val}, 0\n"));
                        out.push_str(&format!("  {p_payload} = extractvalue %Value {val}, 1\n"));
                        let p_ptr = self.next_temp();
                        out.push_str(&format!("  {p_ptr} = call i8* @lip_value_from_struct(i8 {p_tag}, i64 {p_payload})\n"));
                        vals.push_str(&format!("  call void @lip_print(i8* {p_ptr})\n"));
                    }
                    vals.push_str("  call void @lip_println()\n");
                    let t = self.next_temp();
                    out.push_str(&vals);
                    out.push_str(&format!("  {t} = call i8* @lip_value_none()\n"));
                    t
                }
                Expr::Var(name) => {
                    let mut arg_irs = String::new();
                    let mut arg_vars = Vec::new();
                    for arg in args {
                        let (ir, val) = self.emit_expr(arg)?;
                        arg_irs.push_str(&ir);
                        arg_vars.push(val);
                    }
                    out.push_str(&arg_irs);
                    let arg_list = arg_vars
                        .iter()
                        .map(|v| format!("%Value {v}"))
                        .collect::<Vec<_>>()
                        .join(", ");
                    let t = self.next_temp();
                    out.push_str(&format!(
                        "  {t} = call %Value @{name}({args})\n",
                        name = name,
                        args = arg_list
                    ));
                    t
                }
                _ => {
                    return Err(Diagnostic::error(
                        "function call not yet codegenned".to_string(),
                        Location::unknown(),
                    ))
                }
            },
            _ => {
                eprintln!("DEBUG: unhandled expr: {:?}", expr);
                return Err(Diagnostic::error(
                    "expression not yet codegenned".to_string(),
                    Location::unknown(),
                ));
            }
        };
        Ok((out, result))
    }

    fn emit_native_int_binop(
        &mut self,
        op: BinOp,
        left: &Expr,
        right: &Expr,
        out: &mut String,
        l_var: &str,
        r_var: &str,
    ) -> CodegenResult<(String, String)> {
        let l_payload = self.next_temp();
        let r_payload = self.next_temp();
        writeln!(out, "  {l_payload} = extractvalue %Value {l_var}, 1").unwrap();
        writeln!(out, "  {r_payload} = extractvalue %Value {r_var}, 1").unwrap();

        let result = self.next_temp();
        match op {
            BinOp::Add => writeln!(out, "  {result} = add i64 {l_payload}, {r_payload}").unwrap(),
            BinOp::Sub => writeln!(out, "  {result} = sub i64 {l_payload}, {r_payload}").unwrap(),
            BinOp::Mul => writeln!(out, "  {result} = mul i64 {l_payload}, {r_payload}").unwrap(),
            BinOp::Eq => {
                writeln!(out, "  {result} = icmp eq i64 {l_payload}, {r_payload}").unwrap()
            }
            BinOp::Ne => {
                writeln!(out, "  {result} = icmp ne i64 {l_payload}, {r_payload}").unwrap()
            }
            BinOp::Gt => {
                writeln!(out, "  {result} = icmp sgt i64 {l_payload}, {r_payload}").unwrap()
            }
            BinOp::Lt => {
                writeln!(out, "  {result} = icmp slt i64 {l_payload}, {r_payload}").unwrap()
            }
            BinOp::Ge => {
                writeln!(out, "  {result} = icmp sge i64 {l_payload}, {r_payload}").unwrap()
            }
            BinOp::Le => {
                writeln!(out, "  {result} = icmp sle i64 {l_payload}, {r_payload}").unwrap()
            }
            BinOp::Div => {
                let l_d = self.next_temp();
                let r_d = self.next_temp();
                let result_d = self.next_temp();
                let result_bits = self.next_temp();
                writeln!(out, "  {l_d} = sitofp i64 {l_payload} to double").unwrap();
                writeln!(out, "  {r_d} = sitofp i64 {r_payload} to double").unwrap();
                writeln!(out, "  {result_d} = fdiv double {l_d}, {r_d}").unwrap();
                writeln!(out, "  {result_bits} = bitcast double {result_d} to i64").unwrap();
                let t1 = self.next_temp();
                let t2 = self.next_temp();
                writeln!(out, "  {t1} = insertvalue %Value undef, i8 1, 0").unwrap();
                writeln!(
                    out,
                    "  {t2} = insertvalue %Value {t1}, i64 {result_bits}, 1"
                )
                .unwrap();
                return Ok((out.clone(), t2));
            }
            BinOp::Mod => {
                return self.emit_generic_binop(op, left, right, out, l_var, r_var);
            }
            _ => {
                return Err(Diagnostic::error(
                    "operator not yet codegenned for native int path".to_string(),
                    Location::unknown(),
                ));
            }
        };

        let is_cmp = matches!(
            op,
            BinOp::Eq | BinOp::Ne | BinOp::Gt | BinOp::Lt | BinOp::Ge | BinOp::Le
        );
        let tag = if is_cmp { 2 } else { 0 };
        let ct1 = self.next_temp();
        let ct2 = self.next_temp();
        if is_cmp {
            let result_ext = self.next_temp();
            writeln!(out, "  {result_ext} = zext i1 {result} to i64").unwrap();
            writeln!(out, "  {ct1} = insertvalue %Value undef, i8 {tag}, 0").unwrap();
            writeln!(
                out,
                "  {ct2} = insertvalue %Value {ct1}, i64 {result_ext}, 1"
            )
            .unwrap();
        } else {
            writeln!(out, "  {ct1} = insertvalue %Value undef, i8 {tag}, 0").unwrap();
            writeln!(out, "  {ct2} = insertvalue %Value {ct1}, i64 {result}, 1").unwrap();
        }
        Ok((out.clone(), ct2))
    }

    fn emit_native_decimal_binop(
        &mut self,
        op: BinOp,
        left: &Expr,
        right: &Expr,
        out: &mut String,
        l_var: &str,
        r_var: &str,
    ) -> CodegenResult<(String, String)> {
        let l_payload = self.next_temp();
        let r_payload = self.next_temp();
        writeln!(out, "  {l_payload} = extractvalue %Value {l_var}, 1").unwrap();
        writeln!(out, "  {r_payload} = extractvalue %Value {r_var}, 1").unwrap();

        let l_double = self.next_temp();
        let r_double = self.next_temp();
        writeln!(out, "  {l_double} = bitcast i64 {l_payload} to double").unwrap();
        writeln!(out, "  {r_double} = bitcast i64 {r_payload} to double").unwrap();

        let result = self.next_temp();
        match op {
            BinOp::Add => writeln!(out, "  {result} = fadd double {l_double}, {r_double}").unwrap(),
            BinOp::Sub => writeln!(out, "  {result} = fsub double {l_double}, {r_double}").unwrap(),
            BinOp::Mul => writeln!(out, "  {result} = fmul double {l_double}, {r_double}").unwrap(),
            BinOp::Div => writeln!(out, "  {result} = fdiv double {l_double}, {r_double}").unwrap(),
            BinOp::Eq => {
                writeln!(out, "  {result} = fcmp oeq double {l_double}, {r_double}").unwrap()
            }
            BinOp::Ne => {
                writeln!(out, "  {result} = fcmp une double {l_double}, {r_double}").unwrap()
            }
            BinOp::Gt => {
                writeln!(out, "  {result} = fcmp ogt double {l_double}, {r_double}").unwrap()
            }
            BinOp::Lt => {
                writeln!(out, "  {result} = fcmp olt double {l_double}, {r_double}").unwrap()
            }
            BinOp::Ge => {
                writeln!(out, "  {result} = fcmp oge double {l_double}, {r_double}").unwrap()
            }
            BinOp::Le => {
                writeln!(out, "  {result} = fcmp ole double {l_double}, {r_double}").unwrap()
            }
            BinOp::Mod => {
                return self.emit_generic_binop(op, left, right, out, l_var, r_var);
            }
            _ => {
                return Err(Diagnostic::error(
                    "operator not yet codegenned for native decimal path".to_string(),
                    Location::unknown(),
                ));
            }
        };

        let is_cmp = matches!(
            op,
            BinOp::Eq | BinOp::Ne | BinOp::Gt | BinOp::Lt | BinOp::Ge | BinOp::Le
        );
        let ct1 = self.next_temp();
        let ct2 = self.next_temp();
        if is_cmp {
            let result_ext = self.next_temp();
            writeln!(out, "  {result_ext} = zext i1 {result} to i64").unwrap();
            writeln!(out, "  {ct1} = insertvalue %Value undef, i8 2, 0").unwrap();
            writeln!(
                out,
                "  {ct2} = insertvalue %Value {ct1}, i64 {result_ext}, 1"
            )
            .unwrap();
        } else {
            let result_bits = self.next_temp();
            writeln!(out, "  {result_bits} = bitcast double {result} to i64").unwrap();
            writeln!(out, "  {ct1} = insertvalue %Value undef, i8 1, 0").unwrap();
            writeln!(
                out,
                "  {ct2} = insertvalue %Value {ct1}, i64 {result_bits}, 1"
            )
            .unwrap();
        }
        Ok((out.clone(), ct2))
    }

    fn emit_native_mixed_binop(
        &mut self,
        op: BinOp,
        _left: &Expr,
        _right: &Expr,
        out: &mut String,
        l_var: &str,
        r_var: &str,
        lt: LipType,
        _rt: LipType,
    ) -> CodegenResult<(String, String)> {
        let l_payload = self.next_temp();
        let r_payload = self.next_temp();
        writeln!(out, "  {l_payload} = extractvalue %Value {l_var}, 1").unwrap();
        writeln!(out, "  {r_payload} = extractvalue %Value {r_var}, 1").unwrap();

        let l_dbl = self.next_temp();
        let r_dbl = self.next_temp();
        writeln!(out, "  {l_dbl} = bitcast i64 {l_payload} to double").unwrap();
        writeln!(out, "  {r_dbl} = bitcast i64 {r_payload} to double").unwrap();

        let l_sitofp = self.next_temp();
        let r_sitofp = self.next_temp();
        writeln!(out, "  {l_sitofp} = sitofp i64 {l_payload} to double").unwrap();
        writeln!(out, "  {r_sitofp} = sitofp i64 {r_payload} to double").unwrap();

        let l_is_int = lt == LipType::Int;
        let left_dbl = self.next_temp();
        let right_dbl = self.next_temp();
        writeln!(
            out,
            "  {left_dbl} = select i1 {l_is_int}, double {l_sitofp}, double {l_dbl}"
        )
        .unwrap();
        writeln!(
            out,
            "  {right_dbl} = select i1 {l_is_int}, double {r_dbl}, double {r_sitofp}"
        )
        .unwrap();

        let result = self.next_temp();
        match op {
            BinOp::Add => {
                writeln!(out, "  {result} = fadd double {left_dbl}, {right_dbl}").unwrap()
            }
            BinOp::Sub => {
                writeln!(out, "  {result} = fsub double {left_dbl}, {right_dbl}").unwrap()
            }
            BinOp::Mul => {
                writeln!(out, "  {result} = fmul double {left_dbl}, {right_dbl}").unwrap()
            }
            BinOp::Div => {
                writeln!(out, "  {result} = fdiv double {left_dbl}, {right_dbl}").unwrap()
            }
            BinOp::Eq => {
                writeln!(out, "  {result} = fcmp oeq double {left_dbl}, {right_dbl}").unwrap()
            }
            BinOp::Ne => {
                writeln!(out, "  {result} = fcmp une double {left_dbl}, {right_dbl}").unwrap()
            }
            BinOp::Gt => {
                writeln!(out, "  {result} = fcmp ogt double {left_dbl}, {right_dbl}").unwrap()
            }
            BinOp::Lt => {
                writeln!(out, "  {result} = fcmp olt double {left_dbl}, {right_dbl}").unwrap()
            }
            BinOp::Ge => {
                writeln!(out, "  {result} = fcmp oge double {left_dbl}, {right_dbl}").unwrap()
            }
            BinOp::Le => {
                writeln!(out, "  {result} = fcmp ole double {left_dbl}, {right_dbl}").unwrap()
            }
            BinOp::Mod => {
                let floor_div = self.next_temp();
                let floor_prod = self.next_temp();
                writeln!(out, "  {floor_div} = call double @llvm.floor(double fdiv double {left_dbl}, {right_dbl})").unwrap();
                writeln!(out, "  {floor_prod} = fmul double {floor_div}, {right_dbl}").unwrap();
                writeln!(out, "  {result} = fsub double {left_dbl}, {floor_prod}").unwrap();
            }
            _ => {
                return Err(Diagnostic::error(
                    "operator not yet codegenned for native mixed path".to_string(),
                    Location::unknown(),
                ));
            }
        };

        let is_cmp = matches!(
            op,
            BinOp::Eq | BinOp::Ne | BinOp::Gt | BinOp::Lt | BinOp::Ge | BinOp::Le
        );
        let ct1 = self.next_temp();
        let ct2 = self.next_temp();
        if is_cmp {
            let result_ext = self.next_temp();
            writeln!(out, "  {result_ext} = zext i1 {result} to i64").unwrap();
            writeln!(out, "  {ct1} = insertvalue %Value undef, i8 2, 0").unwrap();
            writeln!(
                out,
                "  {ct2} = insertvalue %Value {ct1}, i64 {result_ext}, 1"
            )
            .unwrap();
        } else if op == BinOp::Mod {
            writeln!(out, "  {ct1} = insertvalue %Value undef, i8 1, 0").unwrap();
            writeln!(out, "  {ct2} = insertvalue %Value {ct1}, i64 {result}, 1").unwrap();
        } else {
            let result_bits = self.next_temp();
            writeln!(out, "  {result_bits} = bitcast double {result} to i64").unwrap();
            writeln!(out, "  {ct1} = insertvalue %Value undef, i8 1, 0").unwrap();
            writeln!(
                out,
                "  {ct2} = insertvalue %Value {ct1}, i64 {result_bits}, 1"
            )
            .unwrap();
        }
        Ok((out.clone(), ct2))
    }

    fn emit_generic_binop(
        &mut self,
        op: BinOp,
        _left: &Expr,
        _right: &Expr,
        out: &mut String,
        l_var: &str,
        r_var: &str,
    ) -> CodegenResult<(String, String)> {
        let rt = match op {
            BinOp::Add => RT_ADD,
            BinOp::Sub => RT_SUB,
            BinOp::Mul => RT_MUL,
            BinOp::Div => RT_DIV,
            BinOp::Mod => RT_MOD,
            BinOp::Pow => RT_POW,
            BinOp::Eq => RT_EQ,
            BinOp::Ne => RT_NE,
            BinOp::Gt => RT_GT,
            BinOp::Lt => RT_LT,
            BinOp::Ge => RT_GE,
            BinOp::Le => RT_LE,
            BinOp::And | BinOp::Or => {
                return Err(Diagnostic::error(
                    "use short-circuit path for and/or".to_string(),
                    Location::unknown(),
                ))
            }
            _ => {
                return Err(Diagnostic::error(
                    "operator not yet codegenned".to_string(),
                    Location::unknown(),
                ))
            }
        };

        let l_tag = self.next_temp();
        let l_payload = self.next_temp();
        writeln!(out, "  {l_tag} = extractvalue %Value {l_var}, 0").unwrap();
        writeln!(out, "  {l_payload} = extractvalue %Value {l_var}, 1").unwrap();
        let l_ptr = self.next_temp();
        writeln!(
            out,
            "  {l_ptr} = call i8* @lip_value_from_struct(i8 {l_tag}, i64 {l_payload})"
        )
        .unwrap();

        let r_tag = self.next_temp();
        let r_payload = self.next_temp();
        writeln!(out, "  {r_tag} = extractvalue %Value {r_var}, 0").unwrap();
        writeln!(out, "  {r_payload} = extractvalue %Value {r_var}, 1").unwrap();
        let r_ptr = self.next_temp();
        writeln!(
            out,
            "  {r_ptr} = call i8* @lip_value_from_struct(i8 {r_tag}, i64 {r_payload})"
        )
        .unwrap();

        let result_ptr = self.next_temp();
        writeln!(
            out,
            "  {result_ptr} = call i8* @{rt}(i8* {l_ptr}, i8* {r_ptr})"
        )
        .unwrap();

        let r_tag2 = self.next_temp();
        let r_payload2 = self.next_temp();
        writeln!(
            out,
            "  {r_tag2} = call i8 @lip_value_extract_tag(i8* {result_ptr})"
        )
        .unwrap();
        writeln!(
            out,
            "  {r_payload2} = call i64 @lip_value_extract_payload(i8* {result_ptr})"
        )
        .unwrap();
        let t = self.next_temp();
        let t2 = self.next_temp();
        writeln!(out, "  {t} = insertvalue %Value undef, i8 {r_tag2}, 0").unwrap();
        writeln!(out, "  {t2} = insertvalue %Value {t}, i64 {r_payload2}, 1").unwrap();
        Ok((out.clone(), t2))
    }

    fn emit_runtime_guarded_binop(
        &mut self,
        op: BinOp,
        _left: &Expr,
        _right: &Expr,
        out: &mut String,
        l_var: &str,
        r_var: &str,
        _lt: LipType,
        _rt: LipType,
    ) -> CodegenResult<(String, String)> {
        let result_slot = self.next_slot();
        let l1 = self.next_label();
        let l2 = self.next_label();
        let l3 = self.next_label();
        let ldec_path = self.next_label();
        let l4 = self.next_label();
        let l5 = self.next_label();
        let _l6 = self.next_label();
        let merge = self.next_label();
        writeln!(out, "  %{result_slot} = alloca %Value").unwrap();

        let l_tag = self.next_temp();
        let r_tag = self.next_temp();
        writeln!(out, "  {l_tag} = extractvalue %Value {l_var}, 0").unwrap();
        writeln!(out, "  {r_tag} = extractvalue %Value {r_var}, 0").unwrap();

        let l_is_int = self.next_temp();
        let r_is_int = self.next_temp();
        let both_int = self.next_temp();
        writeln!(out, "  {l_is_int} = icmp eq i8 {l_tag}, 0").unwrap();
        writeln!(out, "  {r_is_int} = icmp eq i8 {r_tag}, 0").unwrap();
        writeln!(out, "  {both_int} = and i1 {l_is_int}, {r_is_int}").unwrap();
        writeln!(out, "  br i1 {both_int}, label %{l1}, label %{l2}").unwrap();

        writeln!(out, "{l1}:").unwrap();
        let l_payload = self.next_temp();
        let r_payload = self.next_temp();
        writeln!(out, "  {l_payload} = extractvalue %Value {l_var}, 1").unwrap();
        writeln!(out, "  {r_payload} = extractvalue %Value {r_var}, 1").unwrap();

        let result = self.next_temp();
        match op {
            BinOp::Add => writeln!(out, "  {result} = add i64 {l_payload}, {r_payload}").unwrap(),
            BinOp::Sub => writeln!(out, "  {result} = sub i64 {l_payload}, {r_payload}").unwrap(),
            BinOp::Mul => writeln!(out, "  {result} = mul i64 {l_payload}, {r_payload}").unwrap(),
            BinOp::Eq => {
                writeln!(out, "  {result} = icmp eq i64 {l_payload}, {r_payload}").unwrap()
            }
            BinOp::Ne => {
                writeln!(out, "  {result} = icmp ne i64 {l_payload}, {r_payload}").unwrap()
            }
            BinOp::Gt => {
                writeln!(out, "  {result} = icmp sgt i64 {l_payload}, {r_payload}").unwrap()
            }
            BinOp::Lt => {
                writeln!(out, "  {result} = icmp slt i64 {l_payload}, {r_payload}").unwrap()
            }
            BinOp::Ge => {
                writeln!(out, "  {result} = icmp sge i64 {l_payload}, {r_payload}").unwrap()
            }
            BinOp::Le => {
                writeln!(out, "  {result} = icmp sle i64 {l_payload}, {r_payload}").unwrap()
            }
            BinOp::Div => {
                writeln!(out, "  br label %{l3}").unwrap();
                writeln!(out, "  unreachable").unwrap();
            }
            BinOp::Mod => {
                writeln!(out, "  br label %{l5}").unwrap();
                writeln!(out, "  unreachable").unwrap();
            }
            _ => {}
        };

        let is_cmp = matches!(
            op,
            BinOp::Eq | BinOp::Ne | BinOp::Gt | BinOp::Lt | BinOp::Ge | BinOp::Le
        );
        let tag = if is_cmp { 2 } else { 0 };
        if is_cmp {
            let result_ext = self.next_temp();
            writeln!(out, "  {result_ext} = zext i1 {result} to i64").unwrap();
            let ct1 = self.next_temp();
            let ct2 = self.next_temp();
            writeln!(out, "  {ct1} = insertvalue %Value undef, i8 {tag}, 0").unwrap();
            writeln!(
                out,
                "  {ct2} = insertvalue %Value {ct1}, i64 {result_ext}, 1"
            )
            .unwrap();
            writeln!(out, "  store %Value {ct2}, %Value* %{result_slot}").unwrap();
            writeln!(out, "  br label %{merge}").unwrap();
        } else if !matches!(op, BinOp::Div | BinOp::Mod) {
            let ct1 = self.next_temp();
            let ct2 = self.next_temp();
            writeln!(out, "  {ct1} = insertvalue %Value undef, i8 {tag}, 0").unwrap();
            writeln!(out, "  {ct2} = insertvalue %Value {ct1}, i64 {result}, 1").unwrap();
            writeln!(out, "  store %Value {ct2}, %Value* %{result_slot}").unwrap();
            writeln!(out, "  br label %{merge}").unwrap();
        }

        writeln!(out, "{l3}:").unwrap();
        let ld = self.next_temp();
        let rd = self.next_temp();
        let rd2 = self.next_temp();
        let rb = self.next_temp();
        writeln!(out, "  {ld} = sitofp i64 {l_payload} to double").unwrap();
        writeln!(out, "  {rd} = sitofp i64 {r_payload} to double").unwrap();
        writeln!(out, "  {rd2} = fdiv double {ld}, {rd}").unwrap();
        writeln!(out, "  {rb} = bitcast double {rd2} to i64").unwrap();
        let dt1 = self.next_temp();
        let dt2 = self.next_temp();
        writeln!(out, "  {dt1} = insertvalue %Value undef, i8 1, 0").unwrap();
        writeln!(out, "  {dt2} = insertvalue %Value {dt1}, i64 {rb}, 1").unwrap();
        writeln!(out, "  store %Value {dt2}, %Value* %{result_slot}").unwrap();
        writeln!(out, "  br label %{merge}").unwrap();

        writeln!(out, "{l2}:").unwrap();
        let ld_ = self.next_temp();
        let rd_ = self.next_temp();
        let bd = self.next_temp();
        writeln!(out, "  {ld_} = icmp eq i8 {l_tag}, 1").unwrap();
        writeln!(out, "  {rd_} = icmp eq i8 {r_tag}, 1").unwrap();
        writeln!(out, "  {bd} = and i1 {ld_}, {rd_}").unwrap();
        writeln!(out, "  br i1 {bd}, label %{ldec_path}, label %{l4}").unwrap();

        writeln!(out, "{ldec_path}:").unwrap();
        match op {
            BinOp::Div | BinOp::Mod => {
                let ct2 = self.next_temp();
                writeln!(out, "  {ct2} = insertvalue %Value undef, i8 2, 0").unwrap();
                writeln!(out, "  {ct2} = insertvalue %Value {ct2}, i64 0, 1").unwrap();
                writeln!(out, "  store %Value {ct2}, %Value* %{result_slot}").unwrap();
                writeln!(out, "  br label %{merge}").unwrap();
                return Ok((out.clone(), ct2));
            }
            _ => {
                let ldp = self.next_temp();
                let rdp = self.next_temp();
                let ldbl = self.next_temp();
                let rdbl = self.next_temp();
                let rres = self.next_temp();
                writeln!(out, "  {ldp} = extractvalue %Value {l_var}, 1").unwrap();
                writeln!(out, "  {rdp} = extractvalue %Value {r_var}, 1").unwrap();
                writeln!(out, "  {ldbl} = bitcast i64 {ldp} to double").unwrap();
                writeln!(out, "  {rdbl} = bitcast i64 {rdp} to double").unwrap();
                match op {
                    BinOp::Add => writeln!(out, "  {rres} = fadd double {ldbl}, {rdbl}").unwrap(),
                    BinOp::Sub => writeln!(out, "  {rres} = fsub double {ldbl}, {rdbl}").unwrap(),
                    BinOp::Mul => writeln!(out, "  {rres} = fmul double {ldbl}, {rdbl}").unwrap(),
                    BinOp::Eq => {
                        writeln!(out, "  {rres} = fcmp oeq double {ldbl}, {rdbl}").unwrap()
                    }
                    BinOp::Ne => {
                        writeln!(out, "  {rres} = fcmp une double {ldbl}, {rdbl}").unwrap()
                    }
                    BinOp::Gt => {
                        writeln!(out, "  {rres} = fcmp ogt double {ldbl}, {rdbl}").unwrap()
                    }
                    BinOp::Lt => {
                        writeln!(out, "  {rres} = fcmp olt double {ldbl}, {rdbl}").unwrap()
                    }
                    BinOp::Ge => {
                        writeln!(out, "  {rres} = fcmp oge double {ldbl}, {rdbl}").unwrap()
                    }
                    BinOp::Le => {
                        writeln!(out, "  {rres} = fcmp ole double {ldbl}, {rdbl}").unwrap()
                    }
                    _ => {}
                }
                let isc = matches!(
                    op,
                    BinOp::Eq | BinOp::Ne | BinOp::Gt | BinOp::Lt | BinOp::Ge | BinOp::Le
                );
                let ct1 = self.next_temp();
                let ct2 = self.next_temp();
                if isc {
                    let re = self.next_temp();
                    writeln!(out, "  {re} = zext i1 {rres} to i64").unwrap();
                    writeln!(out, "  {ct1} = insertvalue %Value undef, i8 2, 0").unwrap();
                    writeln!(out, "  {ct2} = insertvalue %Value {ct1}, i64 {re}, 1").unwrap();
                } else {
                    let rb2 = self.next_temp();
                    writeln!(out, "  {rb2} = bitcast double {rres} to i64").unwrap();
                    writeln!(out, "  {ct1} = insertvalue %Value undef, i8 1, 0").unwrap();
                    writeln!(out, "  {ct2} = insertvalue %Value {ct1}, i64 {rb2}, 1").unwrap();
                }
                writeln!(out, "  store %Value {ct2}, %Value* %{result_slot}").unwrap();
                writeln!(out, "  br label %{merge}").unwrap();
                ();
            }
        }

        // l4: mixed int/decimal path
        let _ = writeln!(out, "{l4}:");
        let l_is_int_m = self.next_temp();
        writeln!(out, "  {l_is_int_m} = icmp eq i8 {l_tag}, 0").unwrap();
        // Extract payloads
        let l_payload_m = self.next_temp();
        let r_payload_m = self.next_temp();
        writeln!(out, "  {l_payload_m} = extractvalue %Value {l_var}, 1").unwrap();
        writeln!(out, "  {r_payload_m} = extractvalue %Value {r_var}, 1").unwrap();
        // Convert int operand with sitofp, decimal operand with bitcast
        let l_sitofp = self.next_temp();
        let l_bitcast = self.next_temp();
        let r_sitofp = self.next_temp();
        let r_bitcast = self.next_temp();
        writeln!(out, "  {l_sitofp} = sitofp i64 {l_payload_m} to double").unwrap();
        writeln!(out, "  {l_bitcast} = bitcast i64 {l_payload_m} to double").unwrap();
        writeln!(out, "  {r_sitofp} = sitofp i64 {r_payload_m} to double").unwrap();
        writeln!(out, "  {r_bitcast} = bitcast i64 {r_payload_m} to double").unwrap();
        // Select: if left is int, left=sitofp(left), right=bitcast(right); else left=bitcast(left), right=sitofp(right)
        let l_dbl_m = self.next_temp();
        let r_dbl_m = self.next_temp();
        writeln!(
            out,
            "  {l_dbl_m} = select i1 {l_is_int_m}, double {l_sitofp}, double {l_bitcast}"
        )
        .unwrap();
        writeln!(
            out,
            "  {r_dbl_m} = select i1 {l_is_int_m}, double {r_bitcast}, double {r_sitofp}"
        )
        .unwrap();
        let result_m = self.next_temp();
        match op {
            BinOp::Add => writeln!(out, "  {result_m} = fadd double {l_dbl_m}, {r_dbl_m}").unwrap(),
            BinOp::Sub => writeln!(out, "  {result_m} = fsub double {l_dbl_m}, {r_dbl_m}").unwrap(),
            BinOp::Mul => writeln!(out, "  {result_m} = fmul double {l_dbl_m}, {r_dbl_m}").unwrap(),
            BinOp::Div => writeln!(out, "  {result_m} = fdiv double {l_dbl_m}, {r_dbl_m}").unwrap(),
            BinOp::Eq => {
                writeln!(out, "  {result_m} = fcmp oeq double {l_dbl_m}, {r_dbl_m}").unwrap()
            }
            BinOp::Ne => {
                writeln!(out, "  {result_m} = fcmp une double {l_dbl_m}, {r_dbl_m}").unwrap()
            }
            BinOp::Gt => {
                writeln!(out, "  {result_m} = fcmp ogt double {l_dbl_m}, {r_dbl_m}").unwrap()
            }
            BinOp::Lt => {
                writeln!(out, "  {result_m} = fcmp olt double {l_dbl_m}, {r_dbl_m}").unwrap()
            }
            BinOp::Ge => {
                writeln!(out, "  {result_m} = fcmp oge double {l_dbl_m}, {r_dbl_m}").unwrap()
            }
            BinOp::Le => {
                writeln!(out, "  {result_m} = fcmp ole double {l_dbl_m}, {r_dbl_m}").unwrap()
            }
            _ => {}
        };
        let is_cmp_m = matches!(
            op,
            BinOp::Eq | BinOp::Ne | BinOp::Gt | BinOp::Lt | BinOp::Ge | BinOp::Le
        );
        let ct1_m = self.next_temp();
        let ct2_m = self.next_temp();
        if is_cmp_m {
            let result_ext_m = self.next_temp();
            writeln!(out, "  {result_ext_m} = zext i1 {result_m} to i64").unwrap();
            writeln!(out, "  {ct1_m} = insertvalue %Value undef, i8 2, 0").unwrap();
            writeln!(
                out,
                "  {ct2_m} = insertvalue %Value {ct1_m}, i64 {result_ext_m}, 1"
            )
            .unwrap();
        } else {
            let result_bits_m = self.next_temp();
            writeln!(out, "  {result_bits_m} = bitcast double {result_m} to i64").unwrap();
            writeln!(out, "  {ct1_m} = insertvalue %Value undef, i8 1, 0").unwrap();
            writeln!(
                out,
                "  {ct2_m} = insertvalue %Value {ct1_m}, i64 {result_bits_m}, 1"
            )
            .unwrap();
        }
        writeln!(out, "  store %Value {ct2_m}, %Value* %{result_slot}").unwrap();
        writeln!(out, "  br label %{merge}").unwrap();

        // l5: mod fallback (both int)
        let _ = writeln!(out, "{l5}:");
        let mod_result = self.next_temp();
        writeln!(out, "  {mod_result} = srem i64 {l_payload}, {r_payload}").unwrap();
        let mt1 = self.next_temp();
        let mt2 = self.next_temp();
        writeln!(out, "  {mt1} = insertvalue %Value undef, i8 0, 0").unwrap();
        writeln!(
            out,
            "  {mt2} = insertvalue %Value {mt1}, i64 {mod_result}, 1"
        )
        .unwrap();
        writeln!(out, "  store %Value {mt2}, %Value* %{result_slot}").unwrap();
        writeln!(out, "  br label %{merge}").unwrap();

        // merge: load result and return
        let _ = writeln!(out, "{merge}:");
        let final_val = self.next_temp();
        writeln!(out, "  {final_val} = load %Value, %Value* %{result_slot}").unwrap();
        Ok((out.clone(), final_val))
    }
    fn emit_short_circuit_and(
        &mut self,
        left: &Expr,
        right: &Expr,
    ) -> CodegenResult<(String, String)> {
        let mut out = String::new();
        let done = self.next_label();
        let skip_right = self.next_label();
        let result_slot = self.next_slot();
        out.push_str(&format!(
            "  %{result_slot} = alloca %Value
"
        ));

        let (l_ir, l_var) = self.emit_expr(left)?;
        out.push_str(&l_ir);
        out.push_str(&format!(
            "  store %Value {l_var}, %Value* %{result_slot}
"
        ));

        let ct = self.next_temp();
        let t_tag = self.next_temp();
        let t_payload = self.next_temp();
        out.push_str(&format!(
            "  {t_tag} = extractvalue %Value {l_var}, 0
"
        ));
        out.push_str(&format!(
            "  {t_payload} = extractvalue %Value {l_var}, 1
"
        ));
        let t_ptr = self.next_temp();
        out.push_str(&format!(
            "  {t_ptr} = call i8* @lip_value_from_struct(i8 {t_tag}, i64 {t_payload})
"
        ));
        out.push_str(&format!(
            "  {ct} = call i32 @lip_is_truthy(i8* {t_ptr})
"
        ));
        let bt = self.next_temp();
        out.push_str(&format!(
            "  {bt} = icmp ne i32 {ct}, 0
"
        ));
        out.push_str(&format!(
            "  br i1 {bt}, label %{skip_right}, label %{done}
"
        ));

        out.push_str(&format!(
            "  {skip_right}:
"
        ));
        let (r_ir, r_var) = self.emit_expr(right)?;
        out.push_str(&r_ir);
        out.push_str(&format!(
            "  store %Value {r_var}, %Value* %{result_slot}
"
        ));
        out.push_str(&format!(
            "  br label %{done}
"
        ));

        out.push_str(&format!(
            "  {done}:
"
        ));
        let t = self.next_temp();
        out.push_str(&format!(
            "  {t} = load %Value, %Value* %{result_slot}
"
        ));

        Ok((out, t))
    }

    fn emit_short_circuit_or(
        &mut self,
        left: &Expr,
        right: &Expr,
    ) -> CodegenResult<(String, String)> {
        let mut out = String::new();
        let done = self.next_label();
        let skip_right = self.next_label();
        let result_slot = self.next_slot();
        out.push_str(&format!(
            "  %{result_slot} = alloca %Value
"
        ));

        let (l_ir, l_var) = self.emit_expr(left)?;
        out.push_str(&l_ir);
        out.push_str(&format!(
            "  store %Value {l_var}, %Value* %{result_slot}
"
        ));

        let ct = self.next_temp();
        let t_tag = self.next_temp();
        let t_payload = self.next_temp();
        out.push_str(&format!(
            "  {t_tag} = extractvalue %Value {l_var}, 0
"
        ));
        out.push_str(&format!(
            "  {t_payload} = extractvalue %Value {l_var}, 1
"
        ));
        let t_ptr = self.next_temp();
        out.push_str(&format!(
            "  {t_ptr} = call i8* @lip_value_from_struct(i8 {t_tag}, i64 {t_payload})
"
        ));
        out.push_str(&format!(
            "  {ct} = call i32 @lip_is_truthy(i8* {t_ptr})
"
        ));
        let bt = self.next_temp();
        out.push_str(&format!(
            "  {bt} = icmp ne i32 {ct}, 0
"
        ));
        out.push_str(&format!(
            "  br i1 {bt}, label %{done}, label %{skip_right}
"
        ));

        out.push_str(&format!(
            "  {skip_right}:
"
        ));
        let (r_ir, r_var) = self.emit_expr(right)?;
        out.push_str(&r_ir);
        out.push_str(&format!(
            "  store %Value {r_var}, %Value* %{result_slot}
"
        ));
        out.push_str(&format!(
            "  br label %{done}
"
        ));

        out.push_str(&format!(
            "  {done}:
"
        ));
        let t = self.next_temp();
        out.push_str(&format!(
            "  {t} = load %Value, %Value* %{result_slot}
"
        ));

        Ok((out, t))
    }

    fn emit_stmt(&mut self, stmt: &Statement) -> CodegenResult<String> {
        let mut out = String::new();
        match stmt {
            Statement::Expr(expr) => {
                let (ir, val) = self.emit_expr(expr)?;
                out.push_str(&ir);
                let p_tag = self.next_temp();
                let p_payload = self.next_temp();
                out.push_str(&format!(
                    "  {p_tag} = extractvalue %Value {val}, 0
"
                ));
                out.push_str(&format!(
                    "  {p_payload} = extractvalue %Value {val}, 1
"
                ));
                let p_ptr = self.next_temp();
                out.push_str(&format!(
                    "  {p_ptr} = call i8* @lip_value_from_struct(i8 {p_tag}, i64 {p_payload})
"
                ));
                out.push_str(&format!(
                    "  call void @lip_print(i8* {p_ptr})
"
                ));
                out.push_str(
                    "  call void @lip_println()
",
                );
            }
            Statement::Print { args } => {
                for arg in args {
                    let (ir, val) = self.emit_expr(arg)?;
                    out.push_str(&ir);
                    let p_tag = self.next_temp();
                    let p_payload = self.next_temp();
                    out.push_str(&format!(
                        "  {p_tag} = extractvalue %Value {val}, 0
"
                    ));
                    out.push_str(&format!(
                        "  {p_payload} = extractvalue %Value {val}, 1
"
                    ));
                    let p_ptr = self.next_temp();
                    out.push_str(&format!(
                        "  {p_ptr} = call i8* @lip_value_from_struct(i8 {p_tag}, i64 {p_payload})
"
                    ));
                    out.push_str(&format!(
                        "  call void @lip_print(i8* {p_ptr})
"
                    ));
                }
                out.push_str(
                    "  call void @lip_println()
",
                );
            }

            Statement::Assign { target, value } => {
                let (ir, val) = self.emit_expr(value)?;
                out.push_str(&ir);
                match target {
                    AssignTarget::Var(name) => {
                        let slot = self.vars.get(name).cloned().unwrap_or_else(|| {
                            let s = self.next_slot();
                            self.vars.insert(name.to_string(), s.clone());
                            s
                        });
                        if !self.vars_allocated.contains(name) {
                            out.push_str(&format!(
                                "  %{slot} = alloca %Value
"
                            ));
                            self.vars_allocated.insert(name.to_string());
                        }
                        if self.vars_initialized.contains(name) {
                            let old_val = self.next_temp();
                            out.push_str(&format!(
                                "  {old_val} = load %Value, %Value* %{slot}
"
                            ));
                            let r_tag = self.next_temp();
                            let r_payload = self.next_temp();
                            out.push_str(&format!(
                                "  {r_tag} = extractvalue %Value {old_val}, 0
"
                            ));
                            out.push_str(&format!(
                                "  {r_payload} = extractvalue %Value {old_val}, 1
"
                            ));
                            let r_ptr = self.next_temp();
                            out.push_str(&format!("  {r_ptr} = call i8* @lip_value_from_struct(i8 {r_tag}, i64 {r_payload})
"));
                            out.push_str(&format!("  call void @lip_release(i8* {r_ptr})\n"));
                        }
                        out.push_str(&format!(
                            "  store %Value {val}, %Value* %{slot}
"
                        ));
                        self.vars_initialized.insert(name.to_string());
                        self.vars_types
                            .insert(name.to_string(), self.expr_type(value));
                        self.vars_unstable.insert(name.to_string());
                    }
                    _ => {
                        return Err(Diagnostic::error(
                            "item/slice assignment not yet codegenned".to_string(),
                            Location::unknown(),
                        ))
                    }
                }
            }

            Statement::If { branches, orelse } => {
                let merge = self.next_label();
                let fallthrough = self.next_label();
                let last = branches.len() - 1;
                for (i, (cond, body)) in branches.iter().enumerate() {
                    let then_label = self.next_label();
                    let next_label = if i < last {
                        self.next_label()
                    } else {
                        fallthrough.clone()
                    };
                    let (cond_ir, cond_var) = self.emit_expr(cond)?;
                    out.push_str(&cond_ir);
                    let ct = self.next_temp();
                    let t_tag = self.next_temp();
                    let t_payload = self.next_temp();
                    out.push_str(&format!(
                        "  {t_tag} = extractvalue %Value {cond_var}, 0
"
                    ));
                    out.push_str(&format!(
                        "  {t_payload} = extractvalue %Value {cond_var}, 1
"
                    ));
                    let t_ptr = self.next_temp();
                    out.push_str(&format!(
                        "  {t_ptr} = call i8* @lip_value_from_struct(i8 {t_tag}, i64 {t_payload})
"
                    ));
                    out.push_str(&format!(
                        "  {ct} = call i32 @lip_is_truthy(i8* {t_ptr})
"
                    ));
                    let bt = self.next_temp();
                    out.push_str(&format!(
                        "  {bt} = icmp ne i32 {ct}, 0
"
                    ));
                    out.push_str(&format!(
                        "  br i1 {bt}, label %{then_label}, label %{next_label}\n"
                    ));
                    out.push_str(&self.emit_label(&then_label));
                    for s in body {
                        out.push_str(&self.emit_stmt(s)?);
                    }
                    if !self.block_terminated {
                        out.push_str(&self.emit_terminator(&format!("br label %{merge}")));
                    }
                    out.push_str(&self.emit_label(&next_label));
                }
                if let Some(o) = orelse {
                    for s in o {
                        out.push_str(&self.emit_stmt(s)?);
                    }
                    if !self.block_terminated {
                        out.push_str(&self.emit_terminator(&format!("br label %{merge}")));
                    }
                }
                out.push_str(&self.emit_label(&merge));
            }

            Statement::While { condition, body } => {
                let loop_label = self.next_label();
                let exit_label = self.next_label();
                out.push_str(&self.emit_terminator(&format!("br label %{loop_label}")));
                out.push_str(&self.emit_label(&loop_label));
                let (cond_ir, cond_var) = self.emit_expr(condition)?;
                out.push_str(&cond_ir);
                let ct = self.next_temp();
                let t_tag = self.next_temp();
                let t_payload = self.next_temp();
                out.push_str(&format!(
                    "  {t_tag} = extractvalue %Value {cond_var}, 0
"
                ));
                out.push_str(&format!(
                    "  {t_payload} = extractvalue %Value {cond_var}, 1
"
                ));
                let t_ptr = self.next_temp();
                out.push_str(&format!(
                    "  {t_ptr} = call i8* @lip_value_from_struct(i8 {t_tag}, i64 {t_payload})
"
                ));
                out.push_str(&format!(
                    "  {ct} = call i32 @lip_is_truthy(i8* {t_ptr})
"
                ));
                let bt = self.next_temp();
                out.push_str(&format!(
                    "  {bt} = icmp ne i32 {ct}, 0
"
                ));
                let body_label = self.next_label();
                out.push_str(&format!(
                    "  br i1 {bt}, label %{body_label}, label %{exit_label}\n"
                ));
                self.block_terminated = true;
                out.push_str(&self.emit_label(&body_label));
                for s in body {
                    out.push_str(&self.emit_stmt(s)?);
                }
                if !self.block_terminated {
                    out.push_str(&self.emit_terminator(&format!("br label %{loop_label}")));
                }
                out.push_str(&self.emit_label(&exit_label));
            }

            Statement::For {
                target,
                iterable,
                body,
            } => {
                let stop = match iterable {
                    Expr::Call { func, args }
                        if matches!(func.as_ref(), Expr::Var(n) if n == "range")
                            && args.len() == 1 =>
                    {
                        args[0].clone()
                    }
                    _ => {
                        return Err(Diagnostic::error(
                            "for loop only supports range() for now".to_string(),
                            Location::unknown(),
                        ))
                    }
                };
                let use_native_counter = self.can_use_native_loop_counter(body);
                let loop_label = self.next_label();
                let exit_label = self.next_label();

                if use_native_counter {
                    let counter_slot = self.next_slot();
                    self.vars
                        .insert(format!("__for_counter_{target}"), counter_slot.clone());
                    let target_slot = self.next_slot();
                    self.vars.insert(target.clone(), target_slot.clone());
                    out.push_str(&format!("  %{counter_slot} = alloca i64\n"));
                    out.push_str(&format!("  %{target_slot} = alloca %Value\n"));
                    self.vars_allocated
                        .insert(format!("__for_counter_{target}"));
                    self.vars_allocated.insert(target.clone());
                    out.push_str(&format!("  store i64 0, i64* %{counter_slot}\n"));
                    out.push_str(&format!("  store %Value undef, %Value* %{target_slot}\n"));
                    let (stop_ir, stop_var) = self.emit_expr(&stop)?;
                    out.push_str(&stop_ir);
                    let stop_tag = self.next_temp();
                    let stop_payload = self.next_temp();
                    out.push_str(&format!(
                        "  {stop_tag} = extractvalue %Value {stop_var}, 0\n"
                    ));
                    out.push_str(&format!(
                        "  {stop_payload} = extractvalue %Value {stop_var}, 1\n"
                    ));
                    let stop_ptr = self.next_temp();
                    out.push_str(&format!("  {stop_ptr} = call i8* @lip_value_from_struct(i8 {stop_tag}, i64 {stop_payload})\n"));
                    let stop_i64 = self.next_temp();
                    out.push_str(&format!(
                        "  {stop_i64} = call i64 @lip_value_extract_payload(i8* {stop_ptr})\n"
                    ));
                    out.push_str(&self.emit_terminator(&format!("br label %{loop_label}")));
                    out.push_str(&self.emit_label(&loop_label));
                    let curr_i64 = self.next_temp();
                    out.push_str(&format!("  {curr_i64} = load i64, i64* %{counter_slot}\n"));
                    let cmp = self.next_temp();
                    out.push_str(&format!("  {cmp} = icmp slt i64 {curr_i64}, {stop_i64}\n"));
                    let body_label = self.next_label();
                    out.push_str(&format!(
                        "  br i1 {cmp}, label %{body_label}, label %{exit_label}\n"
                    ));
                    self.block_terminated = true;
                    out.push_str(&self.emit_label(&body_label));
                    let curr_val_tag = self.next_temp();
                    let curr_val = self.next_temp();
                    out.push_str(&format!(
                        "  {curr_val_tag} = insertvalue %Value undef, i8 0, 0\n"
                    ));
                    out.push_str(&format!(
                        "  {curr_val} = insertvalue %Value {curr_val_tag}, i64 {curr_i64}, 1\n"
                    ));
                    out.push_str(&format!(
                        "  store %Value {curr_val}, %Value* %{target_slot}\n"
                    ));
                    self.vars_types.insert(target.clone(), LipType::Int);
                    for s in body {
                        out.push_str(&self.emit_stmt(s)?);
                    }
                    let next_i64 = self.next_temp();
                    out.push_str(&format!("  {next_i64} = add i64 {curr_i64}, 1\n"));
                    out.push_str(&format!("  store i64 {next_i64}, i64* %{counter_slot}\n"));
                    if !self.block_terminated {
                        out.push_str(&self.emit_terminator(&format!("br label %{loop_label}")));
                    }
                    out.push_str(&self.emit_label(&exit_label));
                } else {
                    // Fall back to generic %Value-based loop
                    let counter_slot = self.next_slot();
                    self.vars
                        .insert(format!("__for_counter_{target}"), counter_slot.clone());
                    let target_slot = self.next_slot();
                    self.vars.insert(target.clone(), target_slot.clone());
                    out.push_str(&format!(
                        "  %{counter_slot} = alloca %Value
"
                    ));
                    out.push_str(&format!(
                        "  %{target_slot} = alloca %Value
"
                    ));
                    self.vars_allocated
                        .insert(format!("__for_counter_{target}"));
                    self.vars_allocated.insert(target.clone());
                    // Fall back to generic %Value-based loop
                    let zero_t1 = self.next_temp();
                    let zero_t2 = self.next_temp();
                    out.push_str(&format!(
                        "  {zero_t1} = insertvalue %Value undef, i8 0, 0\n"
                    ));
                    out.push_str(&format!(
                        "  {zero_t2} = insertvalue %Value {zero_t1}, i64 0, 1\n"
                    ));
                    out.push_str(&format!(
                        "  store %Value {zero_t2}, %Value* %{counter_slot}\n"
                    ));
                    let (stop_ir, stop_var) = self.emit_expr(&stop)?;
                    out.push_str(&stop_ir);
                    out.push_str(&self.emit_terminator(&format!("br label %{loop_label}")));
                    out.push_str(&self.emit_label(&loop_label));
                    let curr = self.next_temp();
                    out.push_str(&format!(
                        "  {curr} = load %Value, %Value* %{counter_slot}\n"
                    ));
                    let curr_tag = self.next_temp();
                    let curr_payload = self.next_temp();
                    out.push_str(&format!("  {curr_tag} = extractvalue %Value {curr}, 0\n"));
                    out.push_str(&format!(
                        "  {curr_payload} = extractvalue %Value {curr}, 1\n"
                    ));
                    let curr_ptr = self.next_temp();
                    out.push_str(&format!("  {curr_ptr} = call i8* @lip_value_from_struct(i8 {curr_tag}, i64 {curr_payload})\n"));
                    let s_tag = self.next_temp();
                    let s_payload = self.next_temp();
                    out.push_str(&format!("  {s_tag} = extractvalue %Value {stop_var}, 0\n"));
                    out.push_str(&format!(
                        "  {s_payload} = extractvalue %Value {stop_var}, 1\n"
                    ));
                    let s_ptr = self.next_temp();
                    out.push_str(&format!("  {s_ptr} = call i8* @lip_value_from_struct(i8 {s_tag}, i64 {s_payload})\n"));
                    let cmp = self.next_temp();
                    out.push_str(&format!(
                        "  {cmp} = call i8* @lip_lt(i8* {curr_ptr}, i8* {s_ptr})\n"
                    ));
                    let ct_tag = self.next_temp();
                    let ct_payload = self.next_temp();
                    out.push_str(&format!(
                        "  {ct_tag} = call i8 @lip_value_extract_tag(i8* {cmp})\n"
                    ));
                    out.push_str(&format!(
                        "  {ct_payload} = call i64 @lip_value_extract_payload(i8* {cmp})\n"
                    ));
                    let ct1 = self.next_temp();
                    let cmp_val = self.next_temp();
                    out.push_str(&format!(
                        "  {ct1} = insertvalue %Value undef, i8 {ct_tag}, 0\n"
                    ));
                    out.push_str(&format!(
                        "  {cmp_val} = insertvalue %Value {ct1}, i64 {ct_payload}, 1\n"
                    ));
                    let ct = self.next_temp();
                    let t_tag = self.next_temp();
                    let t_payload = self.next_temp();
                    out.push_str(&format!("  {t_tag} = extractvalue %Value {cmp_val}, 0\n"));
                    out.push_str(&format!(
                        "  {t_payload} = extractvalue %Value {cmp_val}, 1\n"
                    ));
                    let t_ptr = self.next_temp();
                    out.push_str(&format!("  {t_ptr} = call i8* @lip_value_from_struct(i8 {t_tag}, i64 {t_payload})\n"));
                    out.push_str(&format!("  {ct} = call i32 @lip_is_truthy(i8* {t_ptr})\n"));
                    let bt = self.next_temp();
                    out.push_str(&format!("  {bt} = icmp ne i32 {ct}, 0\n"));
                    let body_label = self.next_label();
                    out.push_str(&format!(
                        "  br i1 {bt}, label %{body_label}, label %{exit_label}\n"
                    ));
                    self.block_terminated = true;
                    out.push_str(&self.emit_label(&body_label));
                    out.push_str(&format!("  store %Value {curr}, %Value* %{target_slot}\n"));
                    for s in body {
                        out.push_str(&self.emit_stmt(s)?);
                    }

                    let one_t1 = self.next_temp();
                    let one_t2 = self.next_temp();
                    out.push_str(&format!("  {one_t1} = insertvalue %Value undef, i8 0, 0\n"));
                    out.push_str(&format!(
                        "  {one_t2} = insertvalue %Value {one_t1}, i64 1, 1\n"
                    ));
                    let one = one_t2;
                    let _next_val = self.next_temp();
                    let n_tag = self.next_temp();
                    let n_payload = self.next_temp();
                    out.push_str(&format!("  {n_tag} = extractvalue %Value {curr}, 0\n"));
                    out.push_str(&format!("  {n_payload} = extractvalue %Value {curr}, 1\n"));
                    let n_ptr = self.next_temp();
                    out.push_str(&format!("  {n_ptr} = call i8* @lip_value_from_struct(i8 {n_tag}, i64 {n_payload})\n"));
                    let o_tag = self.next_temp();
                    let o_payload = self.next_temp();
                    out.push_str(&format!("  {o_tag} = extractvalue %Value {one}, 0\n"));
                    out.push_str(&format!("  {o_payload} = extractvalue %Value {one}, 1\n"));
                    let o_ptr = self.next_temp();
                    out.push_str(&format!("  {o_ptr} = call i8* @lip_value_from_struct(i8 {o_tag}, i64 {o_payload})\n"));
                    let next_val2 = self.next_temp();
                    out.push_str(&format!(
                        "  {next_val2} = call i8* @lip_add(i8* {n_ptr}, i8* {o_ptr})\n"
                    ));
                    let nt_tag = self.next_temp();
                    let nt_payload = self.next_temp();
                    out.push_str(&format!(
                        "  {nt_tag} = call i8 @lip_value_extract_tag(i8* {next_val2})\n"
                    ));
                    out.push_str(&format!(
                        "  {nt_payload} = call i64 @lip_value_extract_payload(i8* {next_val2})\n"
                    ));
                    let nt1 = self.next_temp();
                    let next_val3 = self.next_temp();
                    out.push_str(&format!(
                        "  {nt1} = insertvalue %Value undef, i8 {nt_tag}, 0\n"
                    ));
                    out.push_str(&format!(
                        "  {next_val3} = insertvalue %Value {nt1}, i64 {nt_payload}, 1\n"
                    ));
                    out.push_str(&format!(
                        "  store %Value {next_val3}, %Value* %{counter_slot}\n"
                    ));
                    if !self.block_terminated {
                        out.push_str(&self.emit_terminator(&format!("br label %{loop_label}")));
                    }
                    out.push_str(&self.emit_label(&exit_label));
                }
            }
            Statement::FuncDef {
                name,
                params,
                defaults: _,
                body,
            } => {
                let saved_vars = std::mem::take(&mut self.vars);
                let saved_allocated = std::mem::take(&mut self.vars_allocated);
                let saved_initialized = std::mem::take(&mut self.vars_initialized);
                let saved_func = self.current_func.clone();
                let saved_terminated = self.block_terminated;
                self.current_func = Some(name.clone());
                self.block_terminated = false;

                self.declared_functions.push((name.clone(), Vec::new()));

                let param_decls: Vec<String> = params
                    .iter()
                    .enumerate()
                    .map(|(i, _)| format!("%Value %arg{i}"))
                    .collect();
                let mut body_ir = String::new();
                body_ir.push_str(&format!(
                    "define %Value @{name}({params}) {{
",
                    name = name,
                    params = param_decls.join(", ")
                ));
                body_ir.push_str(
                    "entry:
",
                );

                for (i, param) in params.iter().enumerate() {
                    let slot = self.next_slot();
                    self.vars.insert(param.clone(), slot.clone());
                    body_ir.push_str(&format!(
                        "  %{slot} = alloca %Value
"
                    ));
                    body_ir.push_str(&format!("  store %Value %arg{i}, %Value* %{slot}\n"));
                    self.vars_allocated.insert(param.clone());
                }

                for s in body {
                    body_ir.push_str(&self.emit_stmt(s)?);
                }

                let has_ret = body.iter().any(|s| matches!(s, Statement::Return { .. }));
                if !has_ret {
                    let none_val = self.next_temp();
                    body_ir.push_str(&format!("  {none_val} = call i8* @lip_value_none()\n"));
                    body_ir.push_str(&format!("  ret %Value {none_val}\n"));
                }

                body_ir.push_str("}\n");
                self.emitted_functions.push(body_ir);

                self.vars = saved_vars;
                self.vars_allocated = saved_allocated;
                self.vars_initialized = saved_initialized;
                self.current_func = saved_func;
                self.block_terminated = saved_terminated;
            }

            Statement::Return { value } => {
                let (ir, val) = match value {
                    Some(v) => self.emit_expr(v)?,
                    None => {
                        let t = self.next_temp();
                        out.push_str(&format!("  {t} = call i8* @lip_value_none()\n"));
                        (String::new(), t)
                    }
                };
                out.push_str(&ir);
                out.push_str(&self.emit_terminator(&format!("ret %Value {val}")));
            }
            Statement::Break | Statement::Continue => {}
            _ => {
                return Err(Diagnostic::error(
                    "statement not yet codegenned".to_string(),
                    Location::unknown(),
                ))
            }
        }
        Ok(out)
    }

    pub fn finish(mut self, program: &Program) -> CodegenResult<String> {
        let mut body = String::new();
        for stmt in &program.statements {
            let s = self.emit_stmt(stmt)?;
            body.push_str(&s);
        }
        let has_ret = program
            .statements
            .iter()
            .any(|s| matches!(s, Statement::Return { .. }));
        if !has_ret && !self.block_terminated {
            body.push_str("  ret void\n");
        }

        let mut ir = String::new();
        for l in &self.lines {
            ir.push_str(l);
            ir.push('\n');
        }
        for func_ir in &self.emitted_functions {
            ir.push_str(func_ir);
            ir.push('\n');
        }
        ir.push_str("define void @main() {\n");
        ir.push_str("entry:\n");
        ir.push_str(&body);
        ir.push_str("}\n");
        Ok(ir)
    }
}
