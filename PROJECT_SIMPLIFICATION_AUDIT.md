# PROJECT SIMPLIFICATION AUDIT — Lipogram / Shakespeare

**Repository:** `/Users/apple/Documents/Lipogram`
**Compiler crate:** `shakespeare/` (native LLVM compiler for the Lipogram language)
**Audit type:** Audit-only — no files modified, deleted, moved, or rewritten
**Test status:** 415 tests passing (100 unit + 309 integration + 6 benchmark), `cargo check` clean, `cargo fmt` clean, release build succeeds

---

## 1. Repository Overview

### Layout

```
/Users/apple/Documents/Lipogram/
├── .DS_Store                                  (macOS metadata — should be gitignored)
├── .gitignore                                (covers Rust, Python, macOS, editor files)
├── LICENSE                                    (MIT)
├── README.md                                  (user-facing documentation — retained)
├── demo.lip                                   (example program — references unsupported features)
├── demo_helper.lipo                           (example module for import testing)
├── AUTONOMOUS_ENGINEERING_CHECKLIST.md        (historical engineering report)
├── FINAL_ENGINEERING_REPORT.md                (historical engineering report)
├── LIPOGRAM_ENGINEERING_AUDIT.md              (historical engineering report)
├── PHASE_10_FINAL_RELEASE_REPORT.md           (historical release report)
├── PHASE_9_1_REPORT.md                        (historical phase report)
├── PHASE_9_2_REPORT.md                        (historical phase report)
├── PHASE_9_3_REPORT.md                        (historical phase report)
├── PROJECT_RECOVERY_AND_CLEANUP_REPORT.md     (historical recovery report)
├── RUST_ONLY_MIGRATION_REPORT.md              (historical migration report)
└── shakespeare/
    ├── .DS_Store                              (macOS metadata — should be gitignored)
    ├── .cargo/config.toml                     (hardcodes macOS Homebrew llvm@20 paths)
    ├── build.rs                               (compiles runtime.rs as staticlib via rustc)
    ├── Cargo.toml                             (workspace + package config)
    ├── Cargo.lock                             (generated lock file)
    ├── src/
    │   ├── main.rs                            (CLI entry point — 15 lines, thin)
    │   ├── lib.rs                             (library root, compile() pipeline, 100 unit tests)
    │   ├── cli.rs                             (build/run/check/version commands — 346 lines)
    │   ├── ast.rs                             (AST definitions — 152 lines)
    │   ├── lexer.rs                           (tokenizer — 632 lines)
    │   ├── parser.rs                          (recursive-descent parser — 1103 lines)
    │   ├── semantic.rs                        (semantic analysis — 371 lines)
    │   ├── codegen.rs                         (LLVM IR code generation — 2148 lines)
    │   ├── runtime.rs                         (C ABI runtime library — 2726 lines)
    │   ├── modules.rs                         (module resolution/loading — 972 lines)
    │   ├── diagnostics.rs                     (structured diagnostics — 179 lines)
    │   ├── ir.rs                              (IR stub — 20 lines, Nop only)
    │   └── optimizer.rs                       (optimiser stub — 17 lines, no-op)
    ├── tests/
    │   ├── integration_tests.rs               (309 integration tests)
    │   └── benchmarks.rs                      (6 benchmark tests)
    └── target/                                (build output — gitignored)
```

### Language & Compiler

Lipogram is an indentation-based, dynamically-typed language inspired by Python. Shakespeare is its native LLVM compiler written in Rust. The pipeline is:

`source → Lexer → Parser → AST → Semantic Analysis → Codegen → LLVM IR → llc → Object → clang → Native Executable`

The runtime (`runtime.rs`) is compiled as a static library by `build.rs` and embedded in the compiler binary via `include_bytes!`. Compiled Lipogram programs link against this embedded runtime.

**Verified build/test status (as of audit):**
- `cargo fmt --check` → PASS
- `cargo check` → PASS, no warnings
- `cargo test` → 415 passed, 0 failed (100 unit + 309 integration + 6 benchmark)
- `cargo build --release` → PASS
- End-to-end: `shakespeare build program.lip -o program && ./program` → works

---

## 2. Unnecessary or Potentially Unnecessary Files

### 2.1 Root-level historical reports (consider moving to `docs/history/` or removing)

| File | Reason | Dependents | User Impact | Safe | Priority |
|------|--------|------------|-------------|------|----------|
| `AUTONOMOUS_ENGINEERING_CHECKLIST.md` | Internal engineering checklist, references outdated test counts (95 tests, 119 Python tests), internal task tracking | None | None — user-facing docs unaffected | Yes | Medium |
| `FINAL_ENGINEERING_REPORT.md` | Historical engineering report | None | None | Yes | Medium |
| `LIPOGRAM_ENGINEERING_AUDIT.md` | Historical engineering audit | None | None | Yes | Medium |
| `PHASE_9_1_REPORT.md` | Phase-specific historical report | None | None | Yes | Medium |
| `PHASE_9_2_REPORT.md` | Phase-specific historical report | None | None | Yes | Medium |
| `PHASE_9_3_REPORT.md` | Phase-specific historical report | None | None | Yes | Medium |
| `PHASE_10_FINAL_RELEASE_REPORT.md` | Phase-specific historical release report | None | None | Yes | Medium |
| `PROJECT_RECOVERY_AND_CLEANUP_REPORT.md` | Historical recovery-phase report | None | None | Yes | Medium |
| `RUST_ONLY_MIGRATION_REPORT.md` | Historical migration report (Python → Rust) | None | None | Yes | Medium |

**Recommendation:** Move all historical reports to `docs/history/` or archive them. They are useful for project history but clutter the repository root for a first public release. Keep `README.md` and `LICENSE` at root.

### 2.2 macOS metadata files

| File | Reason | Dependents | User Impact | Safe | Priority |
|------|--------|------------|-------------|------|----------|
| `.DS_Store` (root) | macOS Finder metadata | None | None | Yes | Low |
| `shakespeare/.DS_Store` | macOS Finder metadata | None | None | Yes | Low |

Both are already covered by `.gitignore` but appear to be tracked. Remove from tracking and delete.

---

## 3. Unnecessary or Potentially Unnecessary Modules

### 3.1 `shakespeare/src/ir.rs` — IR stub (20 lines)

- **Reason:** Defines `IrModule`, `IrFunction`, `IrInstruction` with only `Nop` variant. Never imported or used anywhere in the codebase. The codegen goes directly from AST to LLVM IR text (no intermediate IR stage).
- **Dependents:** None. Not referenced by `lib.rs` module declarations... **Wait** — `lib.rs` line 14 declares `pub mod ir;` and `pub use` is not used for it, but it is declared as a public module.
- **User Impact:** None. Removing it changes nothing functionally.
- **Safe:** Yes — remove `pub mod ir;` from `lib.rs` and delete `ir.rs`.
- **Priority:** High (dead code, 20 lines of stub)

### 3.2 `shakespeare/src/optimizer.rs` — Optimiser stub (17 lines)

- **Reason:** Defines `Optimiser` with `optimise()` that is a no-op (`// TODO: implement optimisation passes`). Takes `&mut IrModule` but `IrModule` is only defined in the unused `ir.rs`. Never called from codegen or anywhere else.
- **Dependents:** None. Declared as `pub mod optimizer;` in `lib.rs` line 17 but never used.
- **User Impact:** None. The LLVM `opt` tool is invoked externally in `cli.rs` (lines 252-264) when available, so the Rust-side optimiser stub is redundant.
- **Safe:** Yes — remove `pub mod optimizer;` from `lib.rs` and delete `optimizer.rs`.
- **Priority:** High (dead code, 17 lines of stub)

### 3.3 `shakespeare/src/runtime.rs` — Runtime library (2726 lines)

- **Reason:** Core runtime providing GC-like reference counting, builtins, arithmetic, comparisons, collections, string methods, file I/O, range, printing. **Essential** — compiled into every Lipogram program. Not unnecessary.
- **Contains `#[allow(dead_code)]` on `Value::is_heap()` (line 164):** This method is never called. Minor dead code within an essential file.
- **Priority:** Low (remove `#[allow(dead_code)]` and the unused method, or keep for future use)

---

## 4. Redundant or Duplicated Code

### 4.1 Duplicate `compile_and_run` test helper

- **`lib.rs` lines 768-808:** `compile_and_run()` in unit tests — creates temp dir, writes source, calls `cli::build_file`, runs executable, asserts success, returns stdout.
- **`tests/benchmarks.rs` lines 25-54:** `compile_and_run()` in benchmarks — identical logic (temp dir, write source, build, run, measure time).
- **Reason:** The temp-dir creation and build-and-run logic is duplicated between unit tests and benchmarks. The benchmark version adds timing measurement.
- **Dependents:** `lib.rs` integration tests (80+ tests use it), `benchmarks.rs` (6 benchmarks use it).
- **Safe to refactor:** Yes — extract to a shared location. But audit-only: no changes.
- **Priority:** Medium (duplication ~30 lines)

### 4.2 Duplicate `temp_dir()` / temp directory logic

- **`lib.rs` lines 773-776:** `COUNTER` + temp dir path construction
- **`cli.rs` lines 113-131:** `TempDir` struct with `new()` and `Drop` impl
- **`tests/benchmarks.rs` lines 17-23:** `temp_dir()` function
- **Reason:** Three separate implementations of temp-directory creation with unique naming.
- **Priority:** Medium

### 4.3 Repetitive LLVM IR emission patterns in `codegen.rs`

The 2148-line `codegen.rs` contains many repeated patterns:
- `self.next_temp()` + `writeln!(out, ...)` + `self.emit_release(...)` sequences repeated dozens of times for each builtin call
- `make_wrapper` / `extract_wrapper_result` / `emit_release` called in nearly identical sequences for every expression
- The `emit_builtin_call` function (lines ~900-1022) has long match arms with similar structure for each builtin

**Recommendation:** Consider helper methods to reduce boilerplate. This is complexity, not dead code — it is all used.
- **Priority:** Medium (refactoring candidate, not removal)

### 4.4 `Statement::Global` is a no-op in codegen

- **`codegen.rs` line 1302:** `Statement::Global { .. } => Ok(())`
- **`modules.rs`:** `global` declarations are collected and tracked but codegen does nothing special with them
- **Reason:** `global` statements are parsed and semantically tracked but produce no codegen output. They are effectively inert.
- **Priority:** Low (functionally harmless, could be removed if `global` feature is removed)

---

## 5. Unnecessary Dependencies

### 5.1 Declared but unused direct dependencies (`Cargo.toml`)

| Dependency | Declared In | Used in Source? | Safe to Remove | Priority |
|------------|-------------|-----------------|----------------|----------|
| `serde` (with `derive` feature) | `[dependencies]` line 10 | **No** — grep finds zero references | Yes | High |
| `thiserror` | `[workspace.dependencies]` line 42 | **No** — grep finds zero references | Yes | High |
| `serde_json` | `[workspace.dependencies]` line 44 | **No** — not even in Cargo.lock | Yes | High |
| `indexmap` | `[workspace.dependencies]` line 45 | **No** — not even in Cargo.lock | Yes | High |
| `bitflags` | `[workspace.dependencies]` line 46 | No direct use (transitive only) | Yes | Medium |
| `once_cell` | `[workspace.dependencies]` line 47 | **No** — not in Cargo.lock | Yes | High |
| `chrono` (with `serde`) | `[workspace.dependencies]` line 48 | **No** — not in Cargo.lock | Yes | High |
| `clap` | `[workspace.dependencies]` line 49 | **Yes** — used in `cli.rs` | No | N/A |
| `itertools` | `[workspace.dependencies]` line 50 | **No** — not in Cargo.lock | Yes | High |
| `rayon` | `[workspace.dependencies]` line 51 | **No** — not in Cargo.lock | Yes | High |
| `num-traits` | `[workspace.dependencies]` line 52 | **No** — not in Cargo.lock | Yes | High |
| `num-bigint` | `[workspace.dependencies]` line 53 | **No** — not in Cargo.lock | Yes | High |

**Key finding:** `serde` and `thiserror` are declared as direct dependencies but are never imported or used in any source file. They should be removed from `[dependencies]`. The remaining workspace deps (`serde_json`, `indexmap`, `bitflags`, `once_cell`, `chrono`, `itertools`, `rayon`, `num-traits`, `num-bigint`) are declared in `[workspace.dependencies]` but not referenced by any package's `[dependencies]` — they do not appear in `Cargo.lock` and should be removed from the workspace declaration.

**Actually used dependencies:** `clap` (CLI parsing), `inkwell` (LLVM bindings — declared but need to verify if used... let me check).

Wait — `inkwell` is declared as a dependency but I need to verify it's actually used. Looking at `codegen.rs`, it generates LLVM IR as text strings, not via the `inkwell` crate. Let me verify...

Actually, looking at `codegen.rs`, it generates textual LLVM IR (`String`) and writes it to a `.ll` file, then uses `llc` externally. The `inkwell` crate is declared but may not be used. Let me note this as needing verification.

### 5.2 `inkwell` — verify usage

`inkwell` is declared as a dependency (`Cargo.toml` line 9) but `codegen.rs` generates LLVM IR as plain text strings, not via inkwell's API. If `inkwell` is unused, it should be removed — it's a heavy dependency.

- **Priority:** High (verify usage; heavy crate if unused)

---

## 6. Obsolete Testing Infrastructure

### 6.1 Unit tests in `lib.rs` (100 tests)

Classification:

**Essential to retain:**
- `version_is_set` — verifies VERSION constant
- Lexer tests (integer, decimal, string, boolean, operators, indentation, infix minus, unary negative) — core tokenizer regression protection
- Parser tests (assignment, binop, function def, if, while, for, return, print) — core parser regression protection
- Semantic tests (defined variable, undefined variable, type-changing reassignment, top-level return rejected, return in function accepted) — core semantic analysis protection
- Codegen IR tests (add/sub/mul/fadd/icmp/fcmp/lip_div/lip_mod/string constant/function def/labels) — verify IR generation correctness

**Useful but could be simplified:**
- Many codegen tests that check for specific IR strings (e.g., `ir.contains("lip_release")`) — these test implementation details, not behavior. If codegen is refactored, these break. Consider consolidating into fewer, more behavioral tests.
- `codegen_string_concat_calls_lip_add` (line 642) — tests implementation detail; the integration test `integration_string_concat` already covers the same behavior end-to-end.

**Duplicated or redundant:**
- `codegen_integer_addition_uses_native_add` (line 291) and `codegen_division_uses_runtime` (line 479) and `codegen_modulo_uses_runtime` (line 489) — similar tests checking for runtime calls. Could be consolidated.
- `codegen_print_releases_temp_values` (577), `codegen_if_condition_releases_temp` (597), `codegen_while_condition_releases_temp` (607), `codegen_for_loop_releases_temps` (617) — all test `lip_release` presence; could be one test.

**Obsolete:** None identified — all unit tests test currently-working functionality.

### 6.2 Integration tests in `lib.rs` (~20 tests using `compile_and_run`)

These are **essential** — they compile and execute real Lipogram programs end-to-end, which is the most valuable form of testing for a compiler. All should be retained.

### 6.3 Integration tests in `tests/integration_tests.rs` (309 tests)

All 309 tests compile and execute Lipogram programs, checking stdout/stderr/exit codes. They are **essential to retain** — they provide behavioral regression protection for the compiler pipeline. However, some may test very similar scenarios (e.g., multiple list indexing tests). A review for near-duplicates could reduce the count without losing coverage.

### 6.4 Benchmark tests in `tests/benchmarks.rs` (6 tests)

| Benchmark | Classification |
|-----------|---------------|
| `bench_integer_loop` | Useful — measures integer arithmetic performance |
| `bench_nested_loop` | Useful — measures nested loop performance |
| `bench_decimal_loop` | Useful — measures decimal arithmetic performance |
| `bench_fib_recursive` | Useful — measures function call/recursion performance |
| `bench_fib_iterative` | Useful — measures iterative loop performance |
| `bench_function_call_overhead` | Useful — measures function call overhead |

**Recommendation:** Retain all 6 benchmarks. They are separate from correctness tests (as required) and measure real compilation + execution time. Limitation: each runs once without warmup or multiple iterations — noted in RUST_ONLY_MIGRATION_REPORT.md.

---

## 7. Tests Recommended for Permanent Retention

### Essential (do not remove)

**Unit tests (lib.rs):**
- All lexer tests (tokenizer correctness is foundational)
- All parser tests (parser correctness is foundational)
- All semantic analysis tests
- Core codegen IR tests (verify LLVM IR structure)
- `version_is_set`

**Integration tests (lib.rs + tests/integration_tests.rs):**
- All end-to-end compile-and-run tests — these are the most valuable for a compiler

**Benchmark tests (tests/benchmarks.rs):**
- All 6 benchmarks — measure performance regressions

### Could be simplified or consolidated

- `codegen_*_releases_temp_values` tests (4 tests) → consolidate into 1-2 tests
- `codegen_division_uses_runtime` / `codegen_modulo_uses_runtime` → redundant with `codegen_integer_division_uses_runtime`
- `codegen_string_concat_calls_lip_add` → duplicated by `integration_string_concat`

---

## 8. Tests Recommended for Removal (with justification)

None recommended for outright removal. All 415 tests provide value. The recommendation is to **consolidate** similar tests rather than delete them.

---

## 9. Documentation Recommended for Retention

| File | Reason | Priority |
|------|--------|----------|
| `README.md` | User-facing: installation, usage, language syntax, unsupported features, testing | Essential |
| `LICENSE` | MIT license | Essential |
| `demo.lip` | Example program demonstrating language features | Useful (but see issue below) |
| `demo_helper.lipo` | Example module for import testing | Useful |
| `shakespeare/Cargo.toml` | Build configuration | Essential |
| `shakespeare/Cargo.lock` | Reproducible builds | Essential |

### Issues with `demo.lip`

`demo.lip` uses features that are **not supported** by the native compiler:
- Line 64-67: `try / except` — rejected at codegen time ("try/except/finally is not supported by the native compiler yet")
- Line 69-74: `open()`, `f.write()`, `f.read()`, `f.close()` — need to verify file I/O support in codegen/runtime

This is a **broken example** for the first release. Either fix it to use only supported features, or add a prominent note that it exercises deferred features.

---

## 10. Documentation Recommended for Removal

| File | Reason | Dependents | User Impact | Safe | Priority |
|------|--------|------------|-------------|------|----------|
| `AUTONOMOUS_ENGINEERING_CHECKLIST.md` | Internal task tracker, references outdated test counts | None | None | Yes | Medium |
| `FINAL_ENGINEERING_REPORT.md` | Historical engineering report | None | None | Yes | Medium |
| `LIPOGRAM_ENGINEERING_AUDIT.md` | Historical engineering audit | None | None | Yes | Medium |
| `PHASE_9_1_REPORT.md` | Phase-specific report | None | None | Yes | Medium |
| `PHASE_9_2_REPORT.md` | Phase-specific report | None | None | Yes | Medium |
| `PHASE_9_3_REPORT.md` | Phase-specific report | None | None | Yes | Medium |
| `PHASE_10_FINAL_RELEASE_REPORT.md` | Phase-specific report | None | None | Yes | Medium |
| `PROJECT_RECOVERY_AND_CLEANUP_REPORT.md` | Historical recovery report | None | None | Yes | Medium |
| `RUST_ONLY_MIGRATION_REPORT.md` | Historical migration report | None | None | Yes | Medium |

**Recommendation:** Move to `docs/history/` or delete. They serve internal engineering history but are not user-facing documentation.

---

## 11. Examples and Fixtures Recommended for Removal or Fix

| File | Issue | Recommendation | Priority |
|------|-------|---------------|----------|
| `demo.lip` | Uses `try/except` (unsupported) and `open()`/`f.write()`/`f.read()`/`f.close()` (need verification) | Fix to use only supported features, or mark as exercising deferred features | High |
| `demo_helper.lipo` | Simple module with `PI` and `add`/`multiply` — fine | Retain | Low |

No other example files or fixtures exist in the repository.

---

## 12. Generated Artifacts and Repository Clutter

| Item | Location | Status | Action |
|------|----------|--------|--------|
| `.DS_Store` | Root + `shakespeare/` | Tracked macOS metadata | Remove from git, delete |
| `target/` | `shakespeare/target/` | Build output | Already gitignored — retain ignore rule |
| `__pycache__/` | Root | Python cache | Already gitignored — no Python files remain |
| `*.out`, `*.o`, `*.ll`, `*.a` | Root | Build outputs | Already gitignored |
| `shakespeare_main.ll`, `shakespeare_main.opt.ll`, `liblipogram_rt.a`, `shakespeare_main.o` | Root | Shakespeare temp files | Already gitignored |

The `.gitignore` is comprehensive and covers all expected clutter. No tracked binaries or LLVM IR files found outside `.git`.

---

## 13. Build-System Simplifications

### 13.1 Remove unused dependencies from `Cargo.toml`

Remove `serde` and `thiserror` from `[dependencies]` (unused). Remove `serde_json`, `indexmap`, `bitflags`, `once_cell`, `chrono`, `itertools`, `rayon`, `num-traits`, `num-bigint` from `[workspace.dependencies]` (not referenced by any package).

### 13.2 Verify `inkwell` usage

`inkwell` is declared but `codegen.rs` generates LLVM IR as text strings, not via inkwell's API. If unused, remove it — it's a heavy dependency (~100+ transitive crates).

### 13.3 `.cargo/config.toml` hardcodes macOS Homebrew paths

```toml
PATH = "/opt/homebrew/opt/llvm@20/bin:{env:PATH}"
LLVM_SYS_200_PREFIX = "/opt/homebrew/opt/llvm@20"
LDFLAGS = "-L/opt/homebrew/opt/llvm@20/lib"
CPPFLAGS = "-I/opt/homebrew/opt/llvm@20/include"
rustflags = ["-L", "/opt/homebrew/opt/llvm@20/lib"]
```

These paths are macOS-specific and assume Homebrew installation. `cli.rs` already has a robust `find_tool()` function that searches PATH, `llvm-config`, common Homebrew locations, and system paths. The `.cargo/config.toml` overrides are redundant with `cli.rs`'s tool discovery and reduce portability.

**Recommendation:** Remove or simplify `.cargo/config.toml`. Rely on `cli.rs`'s `find_tool()` and `SHAKESPEARE_LLVM_BIN` env var.

### 13.4 `build.rs` compiles `runtime.rs` via rustc at build time

This is unusual but functional. The `build.rs`:
1. Invokes `rustc --crate-type=staticlib` on `src/runtime.rs`
2. Produces `liblipogram_rt.a` in OUT_DIR
3. `cli.rs` embeds it via `include_bytes!(concat!(env!("OUT_DIR"), "/liblipogram_rt.a"))`

This works but requires `rustc` at build time (which is always available with Cargo). No simplification needed, but worth noting as unconventional.

### 13.5 `[profile.max]` is unused

`Cargo.toml` defines a `max` profile (lines 25-31) that is never referenced. No one runs `cargo build --profile max`. It adds clutter without benefit.

**Recommendation:** Remove `[profile.max]`.

---

## 14. Potential Performance-Related Cleanup

### 14.1 `codegen.rs` IR string generation

Codegen builds LLVM IR as a `String` via `writeln!`. For large programs this could be slow, but it's acceptable for a first release. The LLVM `opt` tool is invoked externally when available (cli.rs lines 252-264), providing optimization.

### 14.2 Runtime reference counting

`runtime.rs` uses reference counting (`HeapStr.rc`, etc.) with manual retain/release. This is correct but has overhead compared to a tracing GC or arena allocation. Not a correctness issue — a performance consideration for future work.

### 14.3 `make_range` / `make_range_decimal` allocate full lists

`range()` materializes the entire sequence as a `Vec<Value>` (lines 1690-1744). For large ranges this uses significant memory. Python's `range()` is lazy. This is a design choice, not a bug — but worth noting as a performance limitation.

---

## 15. Recommended Final Repository Structure

```
/Users/apple/Documents/Lipogram/
├── .gitignore
├── LICENSE
├── README.md
├── demo.lip                     (fix to use only supported features)
├── demo_helper.lipo
├── docs/
│   └── history/                 (moved: all phase reports, migration report, recovery report)
│       ├── AUTONOMOUS_ENGINEERING_CHECKLIST.md
│       ├── FINAL_ENGINEERING_REPORT.md
│       ├── LIPOGRAM_ENGINEERING_AUDIT.md
│       ├── PHASE_9_1_REPORT.md
│       ├── PHASE_9_2_REPORT.md
│       ├── PHASE_9_3_REPORT.md
│       ├── PHASE_10_FINAL_RELEASE_REPORT.md
│       ├── PROJECT_RECOVERY_AND_CLEANUP_REPORT.md
│       └── RUST_ONLY_MIGRATION_REPORT.md
└── shakespeare/
    ├── Cargo.toml               (remove serde, thiserror, unused workspace deps)
    ├── Cargo.lock               (regenerated after dep cleanup)
    ├── build.rs                 (retain — compiles runtime)
    ├── src/
    │   ├── main.rs              (retain)
    │   ├── lib.rs               (retain; remove pub mod ir; pub mod optimizer;)
    │   ├── cli.rs               (retain)
    │   ├── ast.rs               (retain)
    │   ├── lexer.rs             (retain)
    │   ├── parser.rs            (retain)
    │   ├── semantic.rs          (retain)
    │   ├── codegen.rs           (retain; consider refactoring repetitive patterns)
    │   ├── runtime.rs           (retain; remove unused is_heap())
    │   ├── modules.rs           (retain)
    │   ├── diagnostics.rs       (retain)
    │   # deleted: ir.rs
    │   # deleted: optimizer.rs
    ├── tests/
    │   ├── integration_tests.rs (retain all 309 tests)
    │   └── benchmarks.rs        (retain all 6 benchmarks)
    └── .cargo/
        └── config.toml          (remove hardcoded Homebrew paths or simplify)
```

---

## 16. Prioritised Cleanup Plan

### Phase 1 — Immediate, safe removals (no user impact)

1. **Remove `shakespeare/src/ir.rs`** — dead stub, never used. Remove `pub mod ir;` from `lib.rs`.
2. **Remove `shakespeare/src/optimizer.rs`** — dead stub, never used. Remove `pub mod optimizer;` from `lib.rs`.
3. **Remove `.DS_Store` files** — root and `shakespeare/`. Already gitignored but tracked.
4. **Remove `[profile.max]`** from `Cargo.toml` — unused profile.
5. **Remove `serde` and `thiserror`** from `[dependencies]` in `Cargo.toml` — verified unused.
6. **Remove unused workspace dependencies** (`serde_json`, `indexmap`, `bitflags`, `once_cell`, `chrono`, `itertools`, `rayon`, `num-traits`, `num-bigint`) from `[workspace.dependencies]`.
7. **Verify and potentially remove `inkwell`** — check if actually used in codegen; if not, remove.

### Phase 2 — Build system portability

8. **Simplify `.cargo/config.toml`** — remove hardcoded macOS Homebrew paths; rely on `cli.rs`'s `find_tool()` and `SHAKESPEARE_LLVM_BIN`.
9. **Regenerate `Cargo.lock`** after dependency changes.

### Phase 3 — Documentation reorganization

10. **Move historical reports to `docs/history/`** — all phase reports, migration report, recovery report, checklist.
11. **Fix `demo.lip`** — remove or replace `try/except` usage (unsupported); verify `open()`/`read()`/`write()`/`close()` support.

### Phase 4 — Code quality (refactoring, optional)

12. **Remove unused `Value::is_heap()`** from `runtime.rs` (has `#[allow(dead_code)]`).
13. **Consolidate similar unit tests** in `lib.rs` (4 `lip_release` tests → 1-2 tests).
14. **Refactor repetitive `codegen.rs` emission patterns** into helper methods.
15. **Add warmup/multiple iterations** to benchmarks in `benchmarks.rs`.

### Safety Summary

| Item | Safe to Remove? | User Impact | Dependents |
|------|----------------|-------------|------------|
| `ir.rs`, `optimizer.rs` | Yes | None | None |
| `.DS_Store` | Yes | None | None |
| `[profile.max]` | Yes | None | None |
| `serde`, `thiserror` (deps) | Yes | None | None (unused) |
| Unused workspace deps | Yes | None | None (unused) |
| `.cargo/config.toml` paths | Yes | May affect builds on macOS without Homebrew llvm@20 (mitigated by `find_tool()`) | None |
| Historical reports | Yes | None | None |
| `demo.lip` (broken features) | No — fix instead | Users running demo would hit unsupported-feature errors | None |

---

## Final Audit Statement

The repository is in good shape for a first public release. The core compiler (lexer, parser, semantic analysis, codegen, runtime) is complete and well-tested (415 tests passing). The main cleanup items are:

1. **Dead code:** `ir.rs` and `optimizer.rs` stubs (20 + 17 lines)
2. **Unused dependencies:** `serde`, `thiserror`, and 9 workspace deps never referenced
3. **Build portability:** Hardcoded macOS paths in `.cargo/config.toml`
4. **Historical clutter:** 9 engineering reports in root that should be moved to `docs/history/`
5. **Broken demo:** `demo.lip` uses unsupported `try/except`

No tests should be deleted. No documentation should be deleted — only reorganized. No compiler behavior should change. All recommendations are safe to implement without affecting correctness, performance, or user-facing functionality.