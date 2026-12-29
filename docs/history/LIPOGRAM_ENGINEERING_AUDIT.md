# LIPOGRAM & SHAKESPEARE — ENGINEERING AUDIT

**Project:** Lipogram (language) & Shakespeare (native LLVM compiler)
**Repository:** https://github.com/Sanketh-B-Sekhar/Lipogram
**Worktree audited:** `/Users/apple/.void/worktrees/Lipogram/hi-9718` (branch `hi-9718`)
**Audited state:** working tree (uncommitted changes to `benchmark_full.py` and `shakespeare/src/codegen.rs` included)
**Task type:** Audit-only. No source was modified.

---

## 1. Executive Summary

Lipogram is a small, dynamically-typed, indentation-based scripting language with a Python reference interpreter (`lipogram.py`, ~2,000 lines) and a work-in-progress native compiler called Shakespeare written in Rust (~20,000 lines of source across flat modules).

Shakespeare compiles Lipogram source to LLVM IR text (emitted as strings — **not** via the `inkwell` crate despite it being a dependency), runs `opt -O2`, `llc`, and links with `clang` against a Rust runtime static library. The pipeline is:

> Source → Lexer → Parser → AST → Semantic Analysis → LLVM IR (text) → `opt -O2` → `llc` → object → `clang` link + `liblipogram_rt.a` → native executable

### Overall assessment

| Area | Verdict |
|------|---------|
| Correctness | **Poor.** Multiple confirmed bugs (modulo semantics, lexer of unspaced minus, print spacing, break/no-op, unreachable-code IR, bool arithmetic silently returning None). Most of the language surface described by the reference and tests cannot even be compiled by Shakespeare. |
| Performance | **Poor.** Every value is boxed/refcounted at runtime and constantly marshalled between a `{i8,i64}` by-value LLVM struct and a heap `*mut Value`. No variable is ever truly "stable" in practice because every assignment marks it unstable, so the native fast paths are effectively dead code for real programs. |
| Architecture | **Immature / incomplete.** `ir.rs`, `modules.rs`, and `optimizer.rs` are stubs. The value model is internally inconsistent (IR passes `{i8,i64}` by value; the runtime uses a heap refcounted struct). Scope/global/nonlocal are not implemented in codegen. |
| Developer experience | **Weak.** LLVM toolchain path is hardcoded to macOS Homebrew (`/opt/homebrew/opt/llvm@20/bin`). Error locations are often `unknown`. No `Cargo.lock`/build documentation visible. Benchmarks are not trustworthy as published. |
| Status | Shakespeare is a **prototype / proof of concept**, not a production compiler. It correctly compiles only a small subset (int/decimal literals, basic arithmetic on stable vars, `print`, `if`, `while`, 1-arg `range` for-loops, simple functions). |

**Top recommendation:** Do not add language features. Phase 1 must be a correctness+consistency pass: make the compiler faithfully implement the subset it claims to support, align IR and runtime value models, and fix the confirmed bugs. The prioritised roadmap is in Section 14.

---

## 2. Current Architecture

### 2.1 Files audited (worktree, `shakespeare/src/`)

| File | Role | Status |
|------|------|--------|
| `main.rs` | CLI entry (`ExitCode`) | Complete, minimal |
| `cli.rs` | `build`/`run`/`check`/`version`; drives `rustc`, `opt`, `llc`, `clang` | Complete but with hardcoded paths and fragile runtime build |
| `lib.rs` | `compile(source)`, module wiring, version, inline unit + integration tests | Complete; integration tests require `llc` on PATH |
| `lexer.rs` | Tokenizer with INDENT/DEDENT, negative numbers, string escapes, comma-whitespace tracking | Mostly complete; **has a confirmed minus-lexer bug** |
| `parser.rs` | Recursive-descent parser; full expression precedence; all statements incl. try/import/break | Complete for parsing; parses features codegen cannot emit |
| `ast.rs` | AST nodes (`Expr`, `Statement`, `BinOp`, `UnaryOp`, `AssignTarget`) | Complete; models more than codegen supports |
| `semantic.rs` | Name resolution, scopes, undefined-variable errors, builtin allowlist | Complete but shallow (no types, no shadowing checks) |
| `codegen.rs` | LLVM IR text emission; `%Value` tag+payload; native fast paths; runtime guards | Large (1,946 lines); **many unimplemented paths and correctness bugs** |
| `runtime.rs` | C ABI runtime: heap `Value` struct, refcounting, arithmetic, comparisons, printing | Complete for the subset it covers; **inconsistent with IR value model** |
| `diagnostics.rs` | Structured diagnostics (severity, location, help, builder) | Complete, well designed |
| `ir.rs` | IR module/function/instruction | **STUB** (`IrInstruction::Nop` placeholder) — unused |
| `modules.rs` | Module loader | **STUB** ("module loading not yet implemented") |
| `optimizer.rs` | Optimisation passes | **STUB** (no-op) |

### 2.2 Compilation pipeline (data flow)

1. **Lexer** (`lexer.rs`): `&str` → `Vec<Token>`. Handles indentation, numbers (incl. negative literals), strings, operators, keywords. Tracks `whitespace_after_comma` on `Comma` tokens (a Lipogram print-spacing feature) — but this is never consumed by codegen.
2. **Parser** (`parser.rs`): tokens → `Program`. Recursive descent with correct precedence: `or → and → not → comparison → sum → term → factor → primary`. Parses `if/elif/else`, `while`, `for`, `func` (with defaults), `return`, `global`/`nonlocal`, `import`/`from`, `try/except/finally`, `raise`, `break`/`continue`, lists/dicts/sets, indexing/slicing, method-style attribute access, interpolated strings.
3. **Semantic analysis** (`semantic.rs`): `Program` → `Result<()>`. Resolves names against a stack of scopes + builtin allowlist. Pre-declares function names (forward references OK). Reports undefined variables. Does **not** check types, arity, shadowing, or unreachable code.
4. **Codegen** (`codegen.rs`): `Program` → LLVM IR **text** (string concatenation, not inkwell). Emits `%Value = type { i8, i64 }` globals, extern declarations for the C runtime, string constants, function bodies, and a `define void @main()`. Calls `opt -O2`, `llc`, `clang` from `cli.rs`.
5. **Runtime** (`runtime.rs`): compiled separately as `liblipogram_rt.a` via `rustc --crate-type=staticlib`, linked with `clang`. Defines `Tag`, `Value { ref_count, tag, payload, owns_payload }`, and ~30 `extern "C"` functions (`lip_add`, `lip_mod`, `lip_print`, `lip_is_truthy`, `lip_retain`, `lip_release`, …).
6. **Link**: `clang` links the object + runtime staticlib into a native executable.

### 2.3 Value representation (central design tension)

- **LLVM IR side:** `%Value = type { i8, i64 }` — tag byte + 64-bit payload, passed **by value**. Tags: Int=0, Decimal=1, Bool=2, None=3, String=4 (payload is a `ptrtoint`-ed `i8*` for strings).
- **Runtime side:** `Value` is a heap-allocated, refcounted struct `{ ref_count: usize, tag, payload: u64, owns_payload: bool }`, passed as `*mut Value` across the C ABI.

Every operation that leaves the "native fast path" must marshal `{i8,i64}` → `lip_value_from_struct` (heap `Box::into_raw`) → runtime call → `lip_value_extract_tag/payload` → back to `{i8,i64}`. This means even "native" `add i64` is surrounded by pointer conversions whenever the result is printed, branched on, or passed to another runtime call. The two representations are **not** kept in sync and there is no single source of truth for the value model.

### 2.4 What the compiler actually supports (codegen-emittable)

Based on `codegen.rs` `emit_expr`/`emit_stmt`:
- Literals: `Int`, `Decimal`, `Bool`, `None`, `String`
- Var load/store (all vars are `alloca %Value` stack slots)
- Native fast-path arithmetic/comparison only when **both operands are stable literals or never-reassigned vars** of matching Int/Decimal/mixed type
- Division `Int/Int` → `fdiv double` (produces decimal, matches Python 3)
- `print(...)` (single or multiple args, but **no comma-space rule**)
- `if`/`elif`/`else` with conditional branches
- `while` loops
- `for` loops over `range(n)` (1-arg only); native `i64` counter when body has no assignments, else `%Value`-based
- Function definitions and calls (user functions + `print`); return value or `none`
- Short-circuit `and`/`or` via labels + `lip_is_truthy`

**Not codegen-emittable (hit `"statement/expression not yet codegenned"` or silently no-op):**
- `string()`, `integer()`, `decimal()`, `bool()`, `len()` builtins
- Method calls (`.upper()`, `.append()`), attribute access on values
- Indexing/slicing expressions (`text[0]`, `text[::-1]`)
- List/dict/set literals; item/slice assignment
- `range(2, 6)` and `range(0, 10, 2)` (multi-arg) in for-loops
- `break`/`continue` (silently no-op; no error)
- `global`/`nonlocal` (codegen error)
- `try`/`except`/`finally`/`raise` (codegen error)
- `input()`, `open()`, file I/O
- Unary minus on non-stable operands falls to runtime `lip_neg` (which returns `None` for non-numeric — silent)

---

## 3. Language Design Assessment

The intended design is defined by `lipogram.py` and validated by `test_lipogram.py` (604 lines, ~60 test cases). Shakespeare implements only a fraction of it.

### 3.1 Where the reference and compiler diverge (design vs implementation)

| Feature | Reference (`lipogram.py`) | Shakespeare compiler | Gap |
|---------|---------------------------|----------------------|-----|
| Types | int, decimal, bool, str, none, list, dict, set, tuple | Int/Decimal/Bool/None/String only in codegen | Collections not codegenned |
| Reassignment / type change | Allowed (dynamic) | Allowed semantically, but every assignment marks var **unstable** → disables native fast paths | Correct but kills performance |
| Division | Always float (`10/4 = 2.5`) | `fdiv double` | Matches |
| Modulo | Python floor semantics (`-10 % 3 = 2`) | **Native `srem` = truncated C remainder** (`-10 % 3 = -1`) | **Bug** (Finding C-1) |
| Bool in arithmetic | Raises `RuntimeError` | Runtime returns `None` (no error) | **Bug** (Finding C-2) |
| Bool comparison | Raises for `>`/`<`/`>=`/`<=` | Returns `false` | Bug (Finding C-3) |
| Comparisons across types | Raises (`cmp_op`) | Runtime returns `false`; native fast paths compare directly | Silent deviation |
| Print spacing | Space after comma iff whitespace in source | **Never inserts space** | **Bug** (Finding C-6) |
| `break`/`continue` outside loop | Raises `RuntimeError` | Silently no-op | **Bug** (Finding C-7) |
| `global`/`nonlocal` | Full support | Codegen error | Unimplemented |
| `try`/`except`/`raise` | Full support | Codegen error | Unimplemented |
| `string/integer/decimal/bool/len` | Full support | Not codegenned | Unimplemented |
| Multi-arg `range` | 1–3 args, step≠0 | Only 1-arg range codegenned | Unimplemented |
| String interpolation `${...}` | Supported | Not codegenned | Unimplemented |
| String methods / indexing / slicing | Supported | Not codegenned | Unimplemented |
| `input()` / `open()` / file I/O | Supported | Not codegenned | Unimplemented |
| Modules (`import`/`from`) | `.lipo` files, search path, caching | Stub (`modules.rs`) | Unimplemented |

### 3.2 Design assessment

- **Strengths:** Small, readable syntax; indentation-based blocks; clear separation of int vs decimal; truthiness and formatting rules are well defined in the reference; `global`/`nonlocal` and modules are scoped deliberately rather than bloating the core.
- **Weaknesses:** The reference mixes "language core" (loops, functions) with "builtin-heavy" features (`input`, `open`, `.upper()`, string interpolation) that blur the stdlib boundary. There is no formal spec beyond the interpreter, so Shakespeare can only guess at intended semantics — and it guesses wrong in several places (modulo, bool arithmetic, print spacing).
- **Recommendation:** Keep the core small (variables, int/decimal/bool/str/none, arithmetic, comparisons, logic, if/while/for, functions, print, len, range). Push `open`, `input`, string methods, and modules into the standard library / module system. Do **not** add features until the existing subset compiles correctly.

---

## 4. Compiler Correctness Findings

Each finding lists file/function, severity, and a concrete recommendation. "Verified" means confirmed by reading the code; "hypothesis" means likely but not executed.

### C-1: Modulo uses truncated (C) remainder, not Python floor semantics — CONFIRMED BUG

- **File:** `shakespeare/src/codegen.rs`, `emit_runtime_guarded_binop`, the `l5:` "mod fallback (both int)" path (line ~1196): `srem i64 {l_payload}, {r_payload}`.
- **Why it matters:** LLVM `srem` follows C semantics (truncated toward zero): `-10 srem 3 = -1`. Python/Lipogram floor semantics: `-10 % 3 = 2`. The reference runtime `lip_mod` (`runtime.rs` line 443) correctly implements floor-based modulo using float division — but the native fast path bypasses it and gives a different, wrong result for negative dividends.
- **Severity:** Critical
- **Verification:** Code inspection; `emit_runtime_guarded_binop` is reached for any non-stable variable (i.e. virtually all real code after the first reassignment), so `-10 % 3` with a variable produces `-1`.
- **Recommendation:** Replace `srem` with floor-based modulo (`a - floor(a/b)*b`) using `fdiv`+`floor`+`fmul`+`fsub` on i64→double conversions, matching `runtime.rs` and the Python reference. Or route int mod through `lip_mod` consistently.

### C-2: Boolean arithmetic silently produces `None` instead of raising — CONFIRMED BUG

- **File:** `shakespeare/src/runtime.rs`, `binop` (line 329) — no arm for `Tag::Bool` in `add`/`sub`/`mul`; falls to `_ => Value { tag: None, ... }`. `codegen.rs` `LipType::combine` returns `Unknown` for `Bool+Bool Add` → runtime path → `None`.
- **Why it matters:** `test_lipogram.py::test_boolean_in_arithmetic_raises` expects `true + 1` to raise `RuntimeError`. Shakespeare produces `none` with no error. Silent wrong value breaks referential transparency and masks bugs.
- **Severity:** Critical
- **Recommendation:** Make `lip_add`/`lip_sub`/`lip_mul` (and unary `lip_neg`) return an error or a distinguished "raise" value when a bool operand is given, and have codegen propagate it as a runtime error. At minimum, do not silently return `None`.

### C-3: Boolean ordering comparisons return `false` instead of raising — CONFIRMED BUG (behavioral)

- **File:** `shakespeare/src/runtime.rs`, `cmp` (line 196) — `lt`/`le`/`gt`/`ge` return `false` for any `Bool` involvement. Python `cmp_op` raises "Cannot compare booleans".
- **Severity:** High
- **Recommendation:** Match the reference: raise on ordered comparisons involving bools; allow `==`/`!=` on bools.

### C-4: Lexer swallows the minus operator for unspaced subtraction — CONFIRMED BUG

- **File:** `shakespeare/src/lexer.rs`, `tokenize` (line 213): when ch == `'-'` and `peek_next().is_ascii_digit()`, it emits `Int(-N)` **without** a `Minus` token.
- **Why it matters:** `10-3` (no spaces) tokenizes as `Int(10), Int(-3)` — there is no minus operator between them. The parser then sees two consecutive integer literals and fails with "Expected newline" or produces a wrong parse. `10 - 3` (spaced) works. This is inconsistent and breaks a basic expression.
- **Severity:** Critical
- **Recommendation:** Only treat `-` as part of a negative literal at the start of an expression (after `(`, `,`, `=`, another operator, or line start). In infix position, always emit `Minus` and let the parser/operand handle the following literal. This matches the reference `read_negative_number` usage only in statement-start position.

### C-5: Integer overflow wraps silently — CONFIRMED (deviation from reference)

- **File:** `shakespeare/src/codegen.rs` `emit_native_int_binop` (`add i64`, `sub i64`, `mul i64`) and `runtime.rs` `binop` (wrapping `i64` arithmetic).
- **Why it matters:** Lipogram/Python integers are arbitrary precision. `9223372036854775807 + 1` wraps to a negative number in both the native path and `lip_add`. No overflow check exists.
- **Severity:** High
- **Recommendation:** Document i64 range as a known limitation for now, or add LLVM overflow intrinsics (`ssub.with.overflow`, etc.) that branch to a runtime overflow error. For an audit-only phase, flag as a known deviation and add tests.

### C-6: `print` ignores the comma-space rule — CONFIRMED BUG

- **File:** `shakespeare/src/codegen.rs`, `Statement::Print` (line ~1402) and `Expr::Call print` (line ~481).
- **Why it matters:** The lexer records `whitespace_after_comma`, and the reference inserts a single space between args only when there was whitespace after the comma: `print(name, age)` → `"Alex 18"`, `print(name,age)` → `"Alex18"`. Shakespeare calls `lip_print` per arg with no separator → always `"Alex18"`.
- **Severity:** High
- **Recommendation:** Emit `lip_print(" ")` between args when `whitespace_after_comma` is true. The parser/AST does not currently carry the whitespace flag through to `Print.args` — this must be threaded from the lexer through the parser AST into codegen.

### C-7: `break`/`continue` are silent no-ops; `break` outside a loop does not raise — CONFIRMED BUG

- **File:** `shakespeare/src/codegen.rs`, `emit_stmt` (line ~1905): `Statement::Break | Statement::Continue => {}` — emits nothing.
- **Why it matters:** `test_lipogram.py::test_break_outside_loop_raises` expects a `RuntimeError`. Shakespeare silently does nothing, producing a program that runs but behaves incorrectly (loop never breaks). No control-flow labels are emitted.
- **Severity:** High
- **Recommendation:** Implement break/continue with loop-exit/continue labels (track current loop context in Codegen state). Emit an error (or runtime raise) for break/continue outside a loop.

### C-8: Statements after a `return` produce invalid LLVM IR — CONFIRMED BUG

- **File:** `shakespeare/src/codegen.rs`, `emit_stmt` (line ~1372). `emit_terminator` sets `block_terminated = true`, but `emit_stmt` never checks it. A `return` followed by another statement emits instructions after a `ret` terminator.
- **Why it matters:** Produces invalid LLVM (`instructions after terminator`), which `opt`/`llc` may reject or miscompile. No diagnostic points at the source.
- **Severity:** High
- **Recommendation:** Track `block_terminated` and skip/error on statements after a terminator; ideally the semantic pass should flag unreachable code.

### C-9: Top-level `return` produces type-mismatched IR

- **File:** `shakespeare/src/codegen.rs`, `finish` (line ~1916): `main` is `define void @main()`, but a top-level `Return` emits `ret %Value {val}`.
- **Why it matters:** `ret %Value` in a `void` function is invalid IR. `return` outside a function is a semantic error in the reference but is not rejected.
- **Severity:** High
- **Recommendation:** Reject top-level `return` in semantic analysis.

### C-10: Undefined-variable codegen error has `Location::unknown()`

- **File:** `shakespeare/src/codegen.rs`, `Expr::Var` (line ~374): looks up `self.vars`; on miss returns `Diagnostic::error(..., Location::unknown())`.
- **Why it matters:** Semantic analysis should catch undefined variables first, but if codegen is reached directly (e.g. via `compile()`), the user gets no line/column. Poor DX.
- **Severity:** Medium
- **Recommendation:** Carry source locations through `Expr::Var` or ensure semantic analysis always runs before codegen and reports located errors.

### C-11: `has_ret` only inspects direct function body statements — CONFIRMED (latent bug)

- **File:** `shakespeare/src/codegen.rs`, `FuncDef` emission (line ~1876) and `finish` (line ~1922).
- **Why it matters:** A function whose only `return` is nested inside an `if` is treated as "no return", so a `lip_value_none()` + `ret` is appended. This particular case actually works out via fallthrough labels, but the check is fragile and can produce spurious or missing terminators in nested control flow. Combined with C-8, this is a source of invalid IR.
- **Severity:** Medium
- **Recommendation:** Replace the heuristic with proper terminator tracking per block; do not append a fallback return when the last block already terminates.

### C-12: Large-integer modulo loses precision in the runtime — CONFIRMED (hypothesis, code-verified)

- **File:** `shakespeare/src/runtime.rs`, `lip_mod` int/int arm (line 443): `ratio = a.as_i64() as f64 / b.as_i64() as f64; floor_ratio = ratio.floor() as i64`.
- **Why it matters:** For integers beyond 2^53, `f64` division cannot represent the quotient exactly, so `floor_ratio` and the result are wrong. Python computes exact big-int modulo.
- **Severity:** Medium
- **Recommendation:** Implement int modulo with i64 arithmetic: `let q = a.as_i64() / b.as_i64()` then adjust for floor semantics (`if a % b != 0 && (a < 0) != (b < 0) { q -= 1 }`), avoiding f64 entirely. Note this is only reachable via the runtime path; the native path has C-1.

### C-13: Division-by-zero handling is inconsistent

- **File:** `shakespeare/src/codegen.rs` native int div uses `fdiv double` (produces `inf`/`nan`, no trap); `srem i64` by zero is LLVM UB/poison (possible crash); `runtime.rs` `lip_div` does f64 division (`inf` on zero, no panic); `lip_mod` int path divides by zero as f64 → `inf`.
- **Why it matters:** Lipogram should raise on division/modulo by zero (like Python). Shakespeare silently produces `inf`/`nan` or possibly crashes.
- **Severity:** High
- **Recommendation:** Add zero-divisor checks before `fdiv`/`srem` that branch to a runtime "division by zero" error, in both native and runtime paths.

### C-14: `is`/`is not` compare by value, not identity

- **File:** `shakespeare/src/runtime.rs`, `cmp` eq arm (line 198) compares values of the same tag; reference `is` is object identity.
- **Severity:** Low (semantic nuance; identity is fragile in the reference too).
- **Recommendation:** Document that `is` compares value equality for immediate types; revisit if heap objects (strings/collections) are added.

### C-15: NaN/inf comparisons and `fcmp oeq`/`oue`

- **File:** `shakespeare/src/codegen.rs` `emit_native_decimal_binop` uses ordered comparisons (`oeq`, `ogt`, …).
- **Why it matters:** `nan == nan` is `false` with ordered fcmp (correct per IEEE/Python `1.0 == float('nan')` → False). But `nan != nan` → `true` via `une`. This matches Python. No bug here, but `fdiv` by zero producing `inf` then comparing may surprise. Not a finding; noted for completeness.

---

## 5. Performance Bottlenecks

### P-1: Every value is boxed and refcounted at runtime — CRITICAL

- **File:** `shakespeare/src/runtime.rs` (`Value` is `Box`-ed, `lip_retain`/`lip_release`), `shakespeare/src/codegen.rs` (boundary via `lip_value_from_struct` / `lip_value_extract_*`).
- **Impact:** A single `lip_add` performs ~4 heap allocations (two `from_struct` boxes, one `binop` result box, plus extracts) and two refcount operations. Native `add i64` is irrelevant because results are immediately re-boxed for printing/branching.
- **Why it matters:** This is the dominant performance gap vs C/Rust. Boxed refcounted values cannot compete with native registers.

### P-2: The "stable variable" fast path is effectively dead code — CRITICAL

- **File:** `shakespeare/src/codegen.rs`, `vars_unstable` (line ~121) is inserted on **every** assignment (line ~1477); `operand_is_stable` returns false for any unstable var (line ~260); `emit_expr` native paths require `left_stable && right_stable`.
- **Impact:** After the first reassignment of any variable, all operations on it go through the full runtime-guard path (multiple `icmp` branches, `alloca`, `lip_value_from_struct`, runtime calls). Real programs reassign variables constantly (loop counters, accumulators), so the native `add i64`/`fadd double` paths almost never fire.
- **Why it matters:** The compiler advertises native integer/decimal fast paths that are, in practice, unreachable.

### P-3: All variables are `alloca %Value` stack slots, loaded/stored on every use — HIGH

- **File:** `shakespeare/src/codegen.rs`, `vars` map → `alloca %Value` per variable; `emit_expr` loads, `emit_stmt` stores.
- **Impact:** No SSA, no register promotion. Every `x = x + 1` is load → extract → add → insertvalue → store. Memory traffic dominates compute.
- **Why it matters:** Prevents LLVM from scalarizing values into registers; blocks loop-invariant code motion and induction-variable optimizations.

### P-4: Function-call overhead — HIGH

- **File:** `shakespeare/src/codegen.rs` `FuncDef`/`Expr::Call`.
- **Impact:** Every argument and the return value are `%Value` (2 words) passed by value; parameters are copied to `alloca %Value` slots; no inlining at the language level (LLVM `-O2` may inline, but only across the IR it sees).
- **Why it matters:** Recursive and higher-order code is slow; the benchmark `func_call` (factorial) measures this.

### P-5: No custom optimisation passes; optimizer.rs is a stub — MEDIUM

- **File:** `shakespeare/src/optimizer.rs` (no-op), `cli.rs` runs only `opt -O2`.
- **Impact:** Misses Lipogram-specific opportunities (constant folding, type-specialisation, dead-store elimination of unstable vars, string-concat optimization).
- **Why it matters:** LLVM `-O2` is generic; it cannot recover type information erased by the `%Value` boxing.

### P-6: String representation is a pointer into global constants / C strings — MEDIUM

- **File:** `codegen.rs` `add_string` (ptrtoint of global `constant`), `runtime.rs` `Tag::String` payload is `*const c_char`.
- **Impact:** String concatenation allocates a new `CString` per `lip_add` string arm; every string op crosses to C `CStr`. No small-string optimisation, no interning.

### P-7: Compilation invokes four external processes per build — MEDIUM (DX, not runtime perf)

- **File:** `shakespeare/src/cli.rs` `build`: `rustc` (runtime) → `opt` → `llc` → `clang`.
- **Impact:** Compile time is dominated by process spawn + LLVM `-O2`, not by Lipogram-specific work. Benchmarks that compare "Shakespeare execution" without isolating compile time are misleading.

---

## 6. Benchmark Reliability

### B-1: `benchmark.py` is not trustworthy as a performance claim

- **File:** `benchmark.py`.
- **Issues:**
  - Single run per workload (no repetitions, no median, no warmup) → measurement noise dominates, especially on macOS with process startup and LLVM `opt -O2`.
  - Compares Python **interpreter startup + run** against Shakespeare **compile + link + run** in the same timer (`run_shakespeare_build` includes `rustc`/`opt`/`llc`/`clang`). Compile time is not separated from execution time.
  - No output verification rigor beyond `stdout` equality; no dead-code-elimination check (the workload `x = x + i; print(x)` is a live computation, OK, but the string benchmark does `s = s + "a"` then `len(s)` — DCE could remove it if `len` weren't called; `len` isn't codegenned by Shakespeare so this workload likely **fails to compile**).
  - Hardcoded absolute paths (`/Users/apple/Documents/Lipogram/...`, `/opt/homebrew/opt/llvm@20/bin`) — not portable, will not run on another machine/CI.
  - Python reference time includes CPython interpreter startup (~30–50 ms), inflating the "speedup" numerator for tiny workloads.
- **Severity:** High (unsupported performance claims).

### B-2: `benchmark_full.py` is better but still flawed — MEDIUM

- **File:** `benchmark_full.py` (uncommitted changes add median/min/max/stdev and quarantine first run — an improvement).
- **Remaining issues:**
  - Still measures compile+run together for Shakespeare (`build_and_run_*`). No separate execution-only timing.
  - Workloads may not be equivalent across languages (e.g. Shakespeare only codegenns 1-arg `range`; multi-arg `range` workloads cannot compile).
  - No verification that Shakespeare output matches Python/Rust/C (only runtime measured).
  - Warmup = 1 iteration may be insufficient for LLVM JIT-less native code (less relevant) but CPU frequency scaling/cache effects remain.
  - `ITERATIONS = 5` is low for statistical significance on fast workloads.
  - No pinned CPU affinity, no garbage-collection/noise control.
- **Severity:** Medium

### B-3: Recommended benchmarking methodology

- Separate **compile time** (Shakespeare `build`) from **execution time** (run the binary).
- Use `perf`/`time.perf_counter`, N ≥ 10 repetitions, report median + min/max + stdev; quarantine the first run.
- Pin CPU, disable turbo/ASLR where possible, warm up the page cache.
- Verify **output equivalence** against the Python reference for every workload before comparing timing (conformance-first).
- Include dead-code checks (compile a no-op program to measure fixed overhead).
- Report both debug and release builds; report LLVM optimisation level used.
- Make paths relative / discoverable (no hardcoded `/Users/apple/...`).

---

## 7. Runtime Architecture

- **Value model mismatch** (Section 2.3): IR passes `{i8,i64}` by value; runtime uses heap `*mut Value` with `ref_count` and `owns_payload`. The boundary is marshalled on every call. This is the root cause of both the correctness gaps (C-1, C-2) and the performance cliff (P-1).
- **Refcounting is manual and error-prone:** `lip_retain`/`lip_release` are declared but `lip_release` is only emitted in codegen for variable **reassignment** (line ~1468). It is not emitted on scope exit, function return, or temporary cleanup → **memory leaks** for any program that reassigns or drops values (every loop, every function). `owns_payload` only frees string payloads created by concat; other heap Values are never freed unless `lip_release` is called.
- **No stack unwinding / exception handling:** `try`/`except`/`raise` are parsed and semantically accepted but not codegenned. `ReturnException`/`BreakException`/`ContinueException` in the reference have no compiled equivalent beyond the return label scheme.
- **FFI boundary is unsafe-heavy:** `runtime.rs` uses `unsafe { &*v }` throughout with null checks; a null pointer from a codegen bug leads to UB, not a graceful error.

---

## 8. Code Quality and Maintainability

- **Good:** `diagnostics.rs` is well-structured (severity, location, help, builder, Display). `lib.rs` documents the architecture. `cli.rs` is clean clap-based CLI. Unit tests in `lib.rs`/`lexer.rs`/`parser.rs` cover the emitter.
- **Concerns:**
  - `codegen.rs` (1,946 lines) and `runtime.rs` (641 lines) are large single files; no internal module split. Hard to review.
  - Codegen emits IR as raw strings with `format!`/`writeln!` — **no IR validation**. Invalid IR (C-8, C-9) is possible and only surfaced by `llc`.
  - `inkwell` is a dependency but unused; `rayon`, `num-bigint`, `serde_json`, `chrono` etc. are declared but appear unused — dependency bloat.
  - `codegen.rs.bak` (30 KB) is a stale backup left in `src/` — should be removed (it is not compiled, but confuses maintainers).
  - Magic numbers for tags duplicated in `codegen.rs` (`tag_value`) and `runtime.rs` (`Tag` enum) — single source of truth missing.
  - `unreachable!()` / `unimplemented!()`-style paths return `Diagnostic::error("...not yet codegenned")` with `Location::unknown()` — poor errors.
  - `eprintln!("DEBUG: unhandled expr: {:?}", expr)` left in `emit_expr` (line ~530) — debug output in production code.

---

## 9. Developer Experience

- **Build:** Requires Rust toolchain + LLVM 20 (`llc`, `opt`, `clang`) + a Rust compiler to build the runtime staticlib. No `README`/`BUILD.md` found in the audited tree. No `Cargo` feature to vendor or locate LLVM.
- **LLVM discovery:** `cli.rs::llvm_bin_dir` hardcodes `/opt/homebrew/opt/llvm@20/bin` then `/usr/local/opt/llvm@20/bin` then `/usr/bin`. macOS/Homebrew-centric; Linux (`/usr/bin/llc`) and Windows are untested and likely fail.
- **Platform assumptions:** macOS ARM64 first (Homebrew path, `clang` linker). No Windows MSVC support; `find-msvc-tools` in Cargo.lock suggests intent but no code.
- **Error messages:** Many diagnostics use `Location::unknown()`; no source snippets, no caret hints, no suggestions.
- **Testing:** Python tests (`test_lipogram.py`) test the **reference interpreter**, not the compiler. Rust unit tests exist but integration tests in `lib.rs` are gated on `llc` being present. `shakespeare/tests/` and `shakespeare/benches/` are empty directories.
- **Documentation:** No language spec, no contributor guide, no architecture doc beyond `lib.rs` comments.

---

## 10. Portability

| Platform | Status |
|----------|--------|
| macOS ARM64 (Homebrew LLVM 20) | Primary target; `cli.rs` paths match |
| macOS Intel | Likely works if LLVM 20 at `/usr/local/opt/llvm@20/bin` |
| Linux | Untested; `/usr/bin/llc` fallback may work if `llvm-20` installed; `clang` linkage assumed |
| Windows | Not supported; `clang`/MSVC toolchain not handled; path separators hardcoded as `:` |

The `target-aarch64` and `target-x86` inkwell features (unused) hint at intended cross-arch support, but the actual build uses external `llc`/`clang`, so target triples depend on the installed LLVM.

---

## 11. Security and Reliability Concerns

- **Unsafe FFI dereferences:** `runtime.rs` dereferences `*mut Value` with only null checks. A codegen bug passing a dangling/invalid pointer → immediate UB/crash. No validation of tags or payloads.
- **Division by zero:** C-13 — can produce `inf`/`nan` or LLVM UB (`srem` by zero) instead of a clean error.
- **String handling:** String payloads are raw `*const c_char`; no bounds/length tracking. A malformed or non-NUL-terminated string pointer read in `fmt`/`len` reads out of bounds. String concat uses `CString::new(...).unwrap()` — **panics** on interior NUL (a denial-of-service via crafted input, though strings come from source literals, not user input, so low risk today).
- **Integer overflow:** C-5 — silent wrap could lead to unexpected negative indices/loop bounds if indexing were implemented.
- **Resource leaks:** `lip_release` not called on scope exit → leaks grow with program runtime (P-7 / reliability).
- **No sandboxing:** `open()`/`input()` (in the reference) would allow arbitrary file access; not yet compiled, but a future risk.

---

## 12. Missing Tests

The Rust side has **no tests for most of the compiler pipeline**, and the Python tests target the reference, not Shakespeare.

Recommended tests (do not implement now — audit only):

**Codegen IR tests:**
- `print(name, age)` with space emits a space between args (C-6).
- `-10 % 3` yields floor semantics `2` not truncated `-1` (C-1).
- `true + 1` is rejected / raises, not `None` (C-2).
- `10-3` (unspaced minus) tokenizes as `Int(10), Minus, Int(3)` (C-4).
- `break`/`continue` emit branch to loop-exit/continue labels (C-7).
- `return` followed by a statement does not emit instructions after `ret` (C-8).
- Top-level `return` is rejected by semantic analysis (C-9).
- Division by zero produces a runtime error, not `inf`/UB (C-13).

**Conformance tests (Shakespeare vs Python reference):**
- All `test_lipogram.py` cases run through `shakespeare run` and compared to `lipogram.py` output.
- Multi-arg `range(2, 6)`, `range(0, 10, 2)`, negative step — currently fail to compile.
- Bool comparisons, mixed-type comparisons.
- Large integers (> 2^53) for precision (C-12).

**Runtime tests:**
- `lip_mod` int/int with large and negative operands.
- `lip_div`/`lip_mod` by zero → error.
- `lip_add` with bool operand → error.

**Benchmark tests:**
- Benchmark output must match reference before timing is reported.

---

## 13. Runtime Architecture (summary of responsibilities)

| Responsibility | Compiler | Runtime | Status |
|----------------|----------|---------|--------|
| Value representation | `{i8,i64}` by value | heap `Value*` refcounted | **Inconsistent** |
| Arithmetic | native fast path (rare) | `lip_*` C functions | Partial |
| Memory / refcount | `alloca` slots; `lip_release` on reassignment only | `lip_retain`/`lip_release` | **Leaks** |
| Exceptions / control flow | labels + `br` | none | `try`/`break`/`continue` not implemented |
| Printing | `lip_print` per arg | `lip_print`, `lip_println` | Missing comma-space rule |
| Modules | none | none | Stub |

---

## 14. Prioritised Development Roadmap

Priorities (per project): **1. Correctness, 2. Simplicity, 3. Native performance, 4. Maintainability, 5. Extensibility.**

### A. Critical correctness fixes (do first)

| # | Task | Why first | Effort | Risk |
|---|------|-----------|--------|------|
| A1 | Fix modulo to floor semantics (native + runtime consistent) | C-1 changes observable results | Low | Low |
| A2 | Fix lexer unspaced-minus (`10-3`) | C-4 breaks basic expressions | Low | Low |
| A3 | Bool arithmetic/comparison must raise, not return `None`/`false` | C-2/C-3 silent wrong values | Low | Low |
| A4 | `print` comma-space rule | C-6 breaks formatted output | Medium | Low (needs AST threading) |
| A5 | `break`/`continue` emit labels; error outside loop | C-7 silent no-op | Medium | Low |
| A6 | Reject statements after `return` / top-level `return` | C-8/C-9 invalid IR | Low | Low |
| A7 | Division-by-zero error in native + runtime | C-13 crash/`inf` | Medium | Medium |

### B. High-value compiler architecture improvements

| # | Task | Why | Effort | Risk |
|---|------|-----|--------|------|
| B1 | Unify value model: single representation (IR `{i8,i64}` OR heap `Value*`, not both) | Root cause of P-1, C-1, C-2; marshaling overhead | High | High |
| B2 | Implement codegen for the unimplemented subset: `string/int/decimal/bool/len`, multi-arg `range`, lists/dicts/sets, indexing/slicing | Brings compiler up to the reference/test suite | High | Medium |
| B3 | Implement `global`/`nonlocal`, `try`/`except`/`finally`/`raise`, `input`/`open` | Language completeness | High | Medium |
| B4 | Remove `codegen.rs.bak`, split `codegen.rs`/`runtime.rs` into modules, delete unused dependencies | Maintainability | Medium | Low |
| B5 | Carry source locations through all codegen errors | DX | Medium | Low |

### C. Performance improvements (only after correctness)

| # | Task | Why | Effort | Risk |
|---|------|-----|--------|------|
| C1 | Make variables genuinely stable: track reassignment per-variable instead of `vars_unstable` on every assign | Enables native `i64`/`double` fast paths (P-2) | Medium | Medium |
| C2 | SSA / register-promoted locals: replace `alloca %Value` per-var with native `i64`/`double`/`i1` slots for type-stable vars | P-3, P-4; biggest runtime win | High | High |
| C3 | Inline small functions; eliminate `lip_retain`/`lip_release` where provably unnecessary | P-4, memory traffic | High | High |
| C4 | Add LLVM optimisation passes beyond `-O2`; constant folding at language level | P-5 | Medium | Medium |
| C5 | Fix memory leaks: `lip_release` on scope exit/function return | Reliability | Medium | Medium |

### D. Runtime improvements

| # | Task | Effort | Risk |
|---|------|--------|------|
| D1 | Audit `lip_release` call sites; add release on scope exit and temporaries | Medium | Medium |
| D2 | Replace `unwrap()` on `CString::new` with error handling | Low | Low |
| D3 | Validate tag/payload at FFI boundary (debug builds) | Medium | Low |

### E. Testing and benchmarking

| # | Task | Effort | Risk |
|---|------|--------|------|
| E1 | Port `test_lipogram.py` cases to Shakespeare conformance (run both, compare output) | High | Low |
| E2 | Add codegen IR unit tests for A1–A7 | Medium | Low |
| E3 | Rewrite benchmarks: separate compile vs run, median+stdev, output verification, relative paths | Medium | Low |

### F. Developer experience

| # | Task | Effort | Risk |
|---|------|--------|------|
| F1 | Add `README`/`BUILD.md`; discover LLVM via `llvm-config` instead of hardcoded path | Medium | Low |
| F2 | Located error messages + source snippets | Medium | Low |
| F3 | Empty `shakespeare/tests/` and `shakespeare/benches/` — populate or remove | Low | Low |

### G. Future language features (do NOT start yet)

- Modules (`import`/`.lipo`), standard library boundaries, collections, string methods, OOP-style attribute access. **Defer until A–E are complete.** Adding features now would compound the correctness and value-model problems.

---

### Best next engineering task

**A1 — Fix modulo to floor semantics and make native/runtime consistent.**

**Why it comes first:** It is a confirmed, observable correctness bug (C-1) that produces silently wrong results for a core operator, it is small and low-risk, it touches both `codegen.rs` and `runtime.rs` (forcing the team to confront the value-model inconsistency early), and fixing it establishes the pattern of "make the compiled output match the reference interpreter" that every subsequent task depends on. No performance work should begin until correctness is established, and this is the smallest concrete correctness win.

---

## How to read severity labels

- **Critical:** changes observable program output or crashes; must be fixed before any release or performance work.
- **High:** breaks a defined language rule or produces invalid IR / leaks / major perf cliff.
- **Medium:** correctness deviation in edge cases, or significant DX/maintainability issue.
- **Low:** cosmetic, semantic nuance, or future risk.

---

*End of audit. This report is audit-only: no source files were modified, and no Phase 9 work has been begun.*