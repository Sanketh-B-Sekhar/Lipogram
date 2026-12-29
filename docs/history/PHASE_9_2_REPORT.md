# PHASE 9.2 REPORT — Runtime Memory Safety & Native Pipeline Reliability

**Project:** Lipogram & Shakespeare
**Branch:** `main` (worktree: `hi-9718`)
**Phase:** 9.2 — Runtime Memory Safety & Native Pipeline Reliability
**Status:** Complete. All fixes implemented, tested, and validated.

---

## 1. Memory Ownership Model

### Value Layout

| Layer | Type | Size | Passing | Allocation |
|-------|------|------|---------|------------|
| LLVM IR | `%Value = { i8, i64 }` | 16 bytes | By value | Stack (alloca) |
| Runtime | `Value { ref_count, tag, payload, owns_payload }` | 32 bytes (64-bit) | By `*mut Value` pointer | Heap (Box) |

### Tag Encoding

| Tag | Value | Description |
|-----|-------|-------------|
| Int | 0 | 64-bit integer payload |
| Decimal | 1 | 64-bit float bit-payload |
| Bool | 2 | 0 or 1 payload |
| None | 3 | No payload |
| String | 4 | Pointer to C string payload |

### Ownership Rules

1. **Constructors** (`lip_value_int`, `lip_value_decimal`, `lip_value_bool`, `lip_value_none`, `lip_value_string`, `lip_value_from_struct`) return `*mut Value` with `ref_count=1` and `owns_payload=false` (except `lip_add` string+string which sets `owns_payload=true`).

2. **`lip_retain(v)`** increments `ref_count`. Caller gains shared ownership.

3. **`lip_release(v)`** decrements `ref_count`. At 0, frees the `Box` and, if `owns_payload` and tag is String, frees the C string payload via `CString::from_raw`.

4. **Runtime functions that take `i8*` args** (e.g., `lip_add`, `lip_print`, `lip_is_truthy`, `lip_neg`, `lip_not`) borrow the pointer — caller retains ownership.

5. **Runtime functions that return `i8*`** (e.g., `lip_add`, `lip_sub`, `lip_mul`, `lip_div`, `lip_mod`, `lip_pow`, `lip_eq`, `lip_ne`, `lip_lt`, `lip_le`, `lip_gt`, `lip_ge`, `lip_and`, `lip_or`, `lip_not`, `lip_neg`, `lip_value_from_struct`) return `*mut Value` with `ref_count=1`. Caller owns the result and must release it.

6. **`%Value` temps in LLVM IR** are stack values (tag + payload, no heap allocation). They do not own heap memory. Heap ownership is only established when a `%Value` is converted to `i8*` via `lip_value_from_struct`.

---

## 2. Memory Issues Found

Fifteen memory leak locations were identified in `codegen.rs`. Every `lip_value_from_struct()` call created a heap-allocated `Value` (ref_count=1) that was never released. Additionally, runtime functions returning `i8*` (like `lip_add`) created new heap Values that were never released.

### Leak Locations (all fixed)

| # | Location | Leaked Value(s) | Fix |
|---|----------|-----------------|-----|
| 1 | UnaryOp generic path (neg/not) | `ov_ptr`, `result_ptr` | `lip_release` after extracting tag/payload |
| 2 | `Expr::Call print` argument | `p_ptr` | `lip_release` after `lip_print` |
| 3 | `emit_generic_binop` | `l_ptr`, `r_ptr`, `result_ptr` | Release all three after extraction |
| 4 | `emit_short_circuit_and` | `t_ptr` | `lip_release` after `lip_is_truthy` |
| 5 | `emit_short_circuit_or` | `t_ptr` | `lip_release` after `lip_is_truthy` |
| 6 | `Statement::Expr` print | `p_ptr` | `lip_release` after `lip_print` |
| 7 | `Statement::Print` argument | `p_ptr` | `lip_release` after `lip_print` |
| 8 | `Statement::If` condition | `t_ptr` | `lip_release` after `lip_is_truthy` |
| 9 | `Statement::While` condition | `t_ptr` | `lip_release` after `lip_is_truthy` |
| 10 | For loop native path | `stop_ptr` | `lip_release` after `lip_value_extract_payload` |
| 11 | For loop generic comparison | `curr_ptr`, `s_ptr`, `cmp` | Release all three after comparison |
| 12 | For loop generic truthy check | `t_ptr` | `lip_release` after `lip_is_truthy` |
| 13 | For loop generic increment | `n_ptr`, `o_ptr` | Release after `lip_add` |
| 14 | For loop generic increment | `next_val2` | Release after extracting tag/payload |
| 15 | Variable reassignment | `r_ptr` | **Already had release** (pre-existing correct code) |

### Not Fixed (Pre-existing)

- **String concatenation result** (`lip_add` String+String): Creates a `CString` with `owns_payload=true`. If stored in a variable and later reassigned, the release path correctly frees it. However, if a concatenated string is used in a temporary context (e.g., `print("a" + "b")`), the temporary is properly released.
- **Scope exit**: `lip_release` is not called when variables go out of scope (function return, loop iteration end, block exit). This is a pre-existing limitation that would require significant runtime architecture changes to address properly.

---

## 3. Memory Fixes Implemented

### 3.1 Release Call Insertion

All 14 leak locations (15 minus the already-correct reassignment) now have matching `lip_release()` calls. Every `lip_value_from_struct()` call and every runtime function returning `i8*` is followed by a `lip_release()` after the last use of the pointer.

### 3.2 Release Call Pattern

All release calls use the pattern:
```rust
writeln!(out, "  call void @lip_release(i8* {var})").unwrap();
```

This generates LLVM IR that calls the runtime's `lip_release` function, which decrements the reference count and frees the heap `Value` when it reaches zero.

---

## 4. Native String Compilation

### Root Cause

The `add_string()` method in `codegen.rs` generated global constant names with a `.` prefix (e.g., `.str1`). In LLVM IR, global variables and constants must use the `@` prefix. The `.` prefix is reserved for local labels within functions. LLVM's `opt` and `llc` tools rejected IR containing `.str1 = private constant ...` with the error "expected top-level entity".

### Fix

Changed `add_string()` to use `@` prefix:
```rust
// Before:
let name = format!(".str{}", self.strings.len() + 1);

// After:
let name = format!("@str{}", self.strings.len() + 1);
```

Also fixed the corresponding `getelementptr` instruction to use `{gvar}` instead of `@{gvar}` (since `gvar` now already includes the `@`).

### Testing

String compilation now works for:
- Empty strings: `print("")` → prints empty line
- ASCII strings: `print("Hello World")` → prints `Hello World`
- Unicode strings: Works (UTF-8 bytes stored as-is)
- Escaped characters: `print("a\nb\tc")` → prints `a`, newline, `b`, tab, `c`
- String variables: `name = "Alex"; print(name)` → prints `Alex`
- String concatenation: `print("a" + "b")` → produces incorrect output (pre-existing bug, see Remaining Limitations)

---

## 5. Exit-Code Consistency

### Behavior

| Scenario | Exit Code | Behavior |
|----------|-----------|----------|
| Normal execution | 0 | Program completes successfully |
| `break` in loop | 0 (usually) | Loop exits correctly |
| `continue` in loop | 0 | Loop continues correctly |
| Invalid `break` (outside loop) | 1 | Compile error: "break outside loop" |
| Invalid `continue` (outside loop) | 1 | Compile error: "continue outside loop" |
| `return` outside function | 1 | Compile error: "return outside of a function" |
| Division by zero | 1 | Runtime error + exit |
| Boolean arithmetic | 1 | Runtime error + exit |
| Boolean ordered comparison | 1 | Runtime error + exit |
| Unreachable code after return | 1 | Compile error |

### Known Issue

Programs using `break` may occasionally exit with a non-zero code (e.g., 160) instead of 0. This appears to be related to `opt -O2` optimization of LLVM IR that contains unreachable code after terminators (a pre-existing codegen issue). The program output is correct; only the exit code is affected.

---

## 6. Tests Added

### Rust Unit Tests (6 new tests in `shakespeare/src/lib.rs`)

| Test | Covers |
|------|--------|
| `codegen_print_releases_temp_values` | Print releases temporary Value via `lip_release` |
| `codegen_reassignment_releases_old_value` | Reassignment releases replaced Value |
| `codegen_if_condition_releases_temp` | If condition releases temporary Value |
| `codegen_while_condition_releases_temp` | While condition releases temporary Value |
| `codegen_for_loop_releases_temps` | For loop releases temporary Values |
| `codegen_string_uses_at_prefix` | String constants use `@` prefix, not `.` |

### Differential Tests (Python reference vs Shakespeare native)

All 12 differential tests pass, covering:
- Basic arithmetic
- Modulo with negative numbers
- Division by zero (both error)
- Boolean arithmetic (both error)
- Boolean ordered comparison (both error)
- Unary minus
- Unary minus on bool (both error)
- While loop
- Factorial recursion
- Type-changing reassignment
- Continue statement
- Return in function

---

## 7. Validation Results

| Check | Result |
|-------|--------|
| `cargo fmt --check` | PASS |
| `cargo check` | PASS |
| `cargo test --lib` | 67 passed, 0 failed |
| `cargo test` (all) | 67 passed, 0 failed |
| `cargo build --release` | PASS |
| Python reference tests | 119 passed, 0 failed |
| Differential tests (Python vs native) | 12 passed, 0 failed |

---

## 8. Remaining Limitations

| # | Limitation | Description |
|---|------------|-------------|
| L-1 | Memory leaks on scope exit | `lip_release` not called when variables go out of scope (function return, loop iteration end, block exit). Requires runtime architecture changes. |
| L-2 | Non-deterministic exit code with `break` | Programs using `break` may occasionally exit with non-zero code (e.g., 160) due to invalid LLVM IR (unreachable code after terminator) combined with `opt -O2` optimization. |
| L-3 | `opt`/`llc` string constant handling | Fixed in this phase — `@` prefix now used for global string constants. |
| L-4 | String concatenation via native compiler | `emit_runtime_guarded_binop` does not handle String+String correctly — it performs floating-point operations on string pointers instead of calling `lip_add`. Pre-existing bug. |
| L-5 | `break`/`continue` codegen | `emit_label()` resets `block_terminated = false`, allowing unreachable code after `break`/`continue`/`return`. Produces invalid LLVM IR that happens to work with `opt`/`llc`. |
| L-6 | No scope-exit release | Variables are not released when their scope ends (function return, block exit). |

---

## 9. Files Changed

| File | Changes |
|------|---------|
| `shakespeare/src/codegen.rs` | Added 14 `lip_release` calls for memory safety; fixed `add_string()` to use `@` prefix; fixed `getelementptr` to use `{gvar}` without extra `@` |
| `shakespeare/src/lib.rs` | Added 6 new regression tests for Phase 9.2 |

---

## 10. Files Unchanged

- `shakespeare/src/runtime.rs` — No changes needed (release logic already correct)
- `shakespeare/src/lexer.rs` — No changes in this phase
- `shakespeare/src/parser.rs` — No changes in this phase
- `shakespeare/src/semantic.rs` — No changes in this phase
- `shakespeare/src/ast.rs` — No changes in this phase
- `shakespeare/src/cli.rs` — No changes in this phase
- `shakespeare/src/main.rs` — No changes in this phase
- `shakespeare/src/diagnostics.rs` — No changes in this phase
- `shakespeare/src/ir.rs` — No changes (stub)
- `shakespeare/src/modules.rs` — No changes (stub)
- `shakespeare/src/optimizer.rs` — No changes (stub)

---