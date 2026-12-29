# PHASE 0 REPOSITORY RECOVERY & AUDIT RECONCILIATION REPORT

**Project:** Lipogram / Shakespeare
**Repository:** `/Users/apple/Documents/Lipogram`
**Branch:** `main` (up to date with `origin/main`)
**HEAD commit:** `5f273d8` Merge remote-tracking branch 'origin/main' (Dec 24 17:03:20 2026)
**Remote:** `https://github.com/Sanketh-B-Sekhar/Lipogram.git`
**Phase type:** Investigation and recovery planning ONLY — no source files modified.

---

## Executive Summary

`~/Documents/Lipogram` is the **same git repository** as the worktree audited earlier (same HEAD `5f273d8`, same remote), but its **working tree contains extensive uncommitted changes** that represent the "fixed" state described in the earlier development reports. Those changes were **never committed to git**.

Consequently:
- The **git HEAD** (`5f273d8`) is the **old, broken state** (what my earlier worktree audit found: string literals fail to build, division/modulo generate invalid IR, `run` fails on relative paths, no compiler conformance tests, `lithogram_doctor` and `benchmarks` have no source, etc.).
- The **`~/Documents/Lipogram` working tree** is the **new, fixed state** (all defects resolved, 415 tests passing, `lithogram_doctor` and `benchmarks` source present, README present, dead code removed). All of this exists **only as uncommitted modifications and untracked files**.

**Nothing is lost.** The complete fixed source exists locally as uncommitted changes. It can be preserved by `git add` + `git commit`. No history needs to be recovered from the remote or reflog — it was never committed in the first place.

---

## A. Actual Repository Identity

| Item | Value |
|------|-------|
| Absolute path | `/Users/apple/Documents/Lipogram` |
| Git branch | `main` (also `audit-fff0`, `repository-audit-35a2` locally) |
| HEAD commit | `5f273d8` (Merge remote-tracking branch 'origin/main') |
| HEAD date | 2026-12-24 17:03:20 +0530 |
| Remote | `origin` → `https://github.com/Sanketh-B-Sekhar/Lipogram.git` |
| Working tree | **Dirty** — many modifications, deletions, and untracked files |
| Relationship to earlier worktree | Same commit `5f273d8`, but working tree differs substantially |

### Git status (verbatim, key entries)

**Modified (tracked files changed):**
- `.gitignore`, `demo.lip`
- `shakespeare/.cargo/config.toml`, `shakespeare/Cargo.lock`, `shakespeare/Cargo.toml`
- `shakespeare/src/ast.rs`, `cli.rs`, `codegen.rs`, `lexer.rs`, `lib.rs`, `main.rs`, `modules.rs`, `parser.rs`, `runtime.rs`, `semantic.rs`

**Deleted (tracked files removed in working tree):**
- `benchmark.py`, `benchmark_full.py`, `lipogram.py`, `test_lipogram.py`
- `shakespeare/src/ir.rs`, `shakespeare/src/optimizer.rs`

**Untracked (new, never committed):**
- `BENCHMARK_REPORT.md`, `FINAL_PRODUCTION_READINESS_REPORT.md`, `LITHOGRAM_DOCTOR_REPORT.md`, `PROJECT_SIMPLIFICATION_AUDIT.md`, `README.md`
- `benchmarks/` (Cargo.toml, Cargo.lock, src/main.rs)
- `lithogram_doctor/` (Cargo.toml, Cargo.lock, src/*.rs)
- `docs/history/` (9 archived engineering reports)
- `shakespeare/build.rs`, `shakespeare/tests/` (benchmarks.rs, integration_tests.rs)

**Commit history:**
```
5f273d8 Merge remote-tracking branch 'origin/main'
132d103 Complete Shakespeare Phase 8.2 validation and benchmarks
2046913 Initial commit
```
Only 3 commits total. The fixed state described in the reports is **not in any commit**.

---

## B. Current Project Structure

### Tracked at HEAD `5f273d8` (the "old" committed state)

```
.gitignore
LICENSE
benchmark.py                 (Python benchmark script — deleted in working tree)
benchmark_full.py            (Python benchmark suite — deleted in working tree)
demo.lip                     (modified in working tree — fixed version)
demo_helper.lipo
lipogram.py                  (Python reference interpreter — deleted in working tree)
shakespeare/.cargo/config.toml   (modified — simplified)
shakespeare/Cargo.lock       (modified)
shakespeare/Cargo.toml       (modified — inkwell/serde/etc. removed)
shakespeare/src/ast.rs       (modified)
shakespeare/src/cli.rs       (modified — build_file/run_file/find_tool)
shakespeare/src/codegen.rs   (modified — 2146 lines, full implementation)
shakespeare/src/diagnostics.rs
shakespeare/src/ir.rs        (deleted in working tree — was a 20-line stub)
shakespeare/src/lexer.rs     (modified)
shakespeare/src/lib.rs       (modified — no ir/optimizer modules)
shakespeare/src/main.rs      (modified)
shakespeare/src/modules.rs   (modified — full ModuleResolver, 972 lines)
shakespeare/src/optimizer.rs (deleted in working tree — was a 17-line stub)
shakespeare/src/parser.rs    (modified)
shakespeare/src/runtime.rs   (modified — 2718 lines, full runtime)
shakespeare/src/semantic.rs  (modified — 371 lines)
test_lipogram.py             (deleted in working tree — Python reference tests)
```

### Working-tree additions (the "fixed" state, uncommitted)

```
benchmarks/Cargo.toml            (lipogram_benchmarks crate)
benchmarks/Cargo.lock
benchmarks/src/main.rs           (benchmark suite: Shakespeare vs Python vs Rust)

lithogram_doctor/Cargo.toml      (lithogram_doctor crate)
lithogram_doctor/Cargo.lock
lithogram_doctor/src/main.rs     (CLI: check/test/benchmarks)
lithogram_doctor/src/lib.rs      (orchestrator)
lithogram_doctor/src/compiler.rs (7 health checks)
lithogram_doctor/src/environment.rs (9 env diagnostics)
lithogram_doctor/src/output.rs   (coloured output)
lithogram_doctor/src/tests.rs    (cargo test integration)

shakespeare/build.rs             (build script: compiles runtime.rs via rustc)
shakespeare/tests/integration_tests.rs   (309 native compile+run tests)
shakespeare/tests/benchmarks.rs  (6 benchmark tests)

docs/history/*.md                (9 archived engineering reports)
README.md                        (user-facing docs)
```

### Cargo workspace members

There is **no single top-level workspace**. Instead, three independent crates each declare their own `[workspace]`:
- `shakespeare/Cargo.toml` — workspace with member `.` (only `clap` dependency; inkwell/serde/thiserror/9 workspace deps removed)
- `lithogram_doctor/Cargo.toml` — workspace root, path-depends on `../shakespeare`, `clap`
- `benchmarks/Cargo.toml` — workspace root, path-depends on `../shakespeare`

`shakespeare/build.rs` compiles `runtime.rs` to `liblipogram_rt.a` via `rustc --crate-type=staticlib`; `cli.rs` embeds it with `include_bytes!(concat!(env!("OUT_DIR"), "/liblipogram_rt.a"))`. No `rustc` needed at Lipogram compile time.

---

## C. Missing Components — Findings

### C-1. `lithogram_doctor`

**Status:** Source EXISTS and is complete. It was never missing — it was only absent from the clean HEAD checkout because it was added as **untracked files** in the `~/Documents/Lipogram` working tree.

**Location:** `/Users/apple/Documents/Lipogram/lithogram_doctor/`
- `Cargo.toml`, `Cargo.lock`
- `src/main.rs` (59 lines — clap CLI: `check`, `test`, `benchmarks`)
- `src/lib.rs` (138 lines — `run_health_check`, `run_tests`, `run_benchmarks`)
- `src/compiler.rs` (614 lines — 7 compiler health checks)
- `src/environment.rs` (391 lines — 9 environment diagnostics)
- `src/output.rs` (101 lines — coloured terminal output, NO_COLOR support)
- `src/tests.rs` (273 lines — cargo test wrapper for unit/integration/benchmarks)

**Recovery procedure:** `cd /Users/apple/Documents/Lipogram && git add lithogram_doctor/ && git commit -m "..."`. No source reconstruction needed.

**Verification:** `cargo build --release` succeeds; `./target/release/lithogram_doctor` reports "All checks passed" with exit code 0 (confirmed by execution).

### C-2. `benchmarks/` crate

**Status:** Source EXISTS and is complete. Same situation — untracked files in the working tree, absent from HEAD.

**Location:** `/Users/apple/Documents/Lipogram/benchmarks/`
- `Cargo.toml`, `Cargo.lock`
- `src/main.rs` (476 lines — benchmark suite comparing Shakespeare vs Python vs Rust, 8 workloads, median stats, warmup, output verification)

**Recovery procedure:** `git add benchmarks/ && git commit -m "..."`.

**Note:** `benchmarks/Cargo.toml` declares its own `[workspace]`, so it is a separate crate from `shakespeare`. It path-depends on `../shakespeare`.

---

## D. Git History Investigation

### Commits
Only 3 commits exist on `main`:
1. `2046913` Initial commit
2. `132d103` Complete Shakespeare Phase 8.2 validation and benchmarks
3. `5f273d8` Merge remote-tracking branch 'origin/main'` (HEAD)

None of these commits contain the fixed source code. The fixed codegen/runtime/cli, lithogram_doctor, benchmarks, README, tests, etc. are all **uncommitted working-tree changes**.

### Branches
- `main` (current, dirty working tree)
- `audit-fff0` (the worktree I audited earlier — clean at 5f273d8)
- `repository-audit-35a2`
- `remotes/origin/main` → tracks `5f273d8`

### Deleted files (in working tree, not in any commit)
`lipogram.py`, `test_lipogram.py`, `benchmark.py`, `benchmark_full.py` were tracked at HEAD and are deleted in the working tree. They are **not** recoverable from git history beyond HEAD (they were committed at 5f273d8, then deleted in working tree). They can be restored with `git checkout HEAD -- <file>` if desired, but the reports describe a "Rust-only migration" that intentionally removed the Python reference.

### Stashes / reflog / alternate directories
Not investigated (preservation rule: do not apply stashes, do not reset Git). No indication they are needed — all "missing" work is present as uncommitted files.

---

## E. Report Reconciliation

### Core reconciliation finding

The earlier reports (`FINAL_PRODUCTION_READINESS_REPORT.md`, `BENCHMARK_REPORT.md`, `LITHOGRAM_DOCTOR_REPORT.md`, `PROJECT_SIMPLIFICATION_AUDIT.md`, `README.md`) accurately describe the **`~/Documents/Lipogram` working-tree state**, but that state is **not committed to git**. The git HEAD (`5f273d8`) is the old broken state. My earlier worktree audit (clean checkout at 5f273d8) correctly observed the old state.

| Issue | Earlier claim | Evidence at HEAD 5f273d8 | Evidence at ~/Documents/Lipogram working tree | Resolution |
|-------|--------------|--------------------------|-----------------------------------------------|------------|
| String literals | Fixed | **BROKEN** — `.str1 = private constant` without `@`, `llc` fails | **FIXED** — `@str1 = private constant`, `print("hello")` works | Fixed in working tree, uncommitted |
| Print spacing | Fixed | **BROKEN** — `print(1, 2)` → `12` | **FIXED** — `print(1, 2)` → `1 2`, `print(1,2)` → `12` | Fixed in working tree, uncommitted |
| Division/modulo | Fixed | **BROKEN** — invalid LLVM IR (`t23` redefinition, `unreachable`) | **FIXED** — `x/4`→`2.5`, `x%3`→`1`, `7/2`→`3.5` | Fixed in working tree, uncommitted |
| Memory ownership | Leaks fixed | **LEAKS** — no `lip_release_from_struct`, values never released | **FIXED** — `lip_retain_from_struct`/`lip_release_from_struct` with `owns_payload` flag, scope cleanup | Fixed in working tree, uncommitted |
| Integration tests | 309 native tests | **NONE** — only IR-text unit tests in lib.rs | **309** — `tests/integration_tests.rs`, all pass | Fixed in working tree, uncommitted |
| lithogram_doctor | Complete | **SOURCE MISSING** — only `target/` artifacts | **COMPLETE** — full source, builds, passes | Fixed in working tree, uncommitted |
| Benchmark crate | Complete | **SOURCE MISSING** — only `target/` artifacts | **COMPLETE** — `benchmarks/src/main.rs`, 8 workloads | Fixed in working tree, uncommitted |
| README | Updated | **MISSING** | **PRESENT** — 442 lines, complete docs | Fixed in working tree, uncommitted |
| ir.rs / optimizer.rs | Removed | **PRESENT** — 20-line and 17-line stubs | **DELETED** (in working tree) | Fixed in working tree, uncommitted |
| inkwell / serde deps | Removed | **PRESENT** in Cargo.toml | **REMOVED** from Cargo.toml | Fixed in working tree, uncommitted |
| demo.lip | Fixed | **BROKEN** — uses `try`/`except` | **FIXED** — conditional logic only | Fixed in working tree, uncommitted |
| LLVM tool discovery | Portable | **HARDCODED** — `/opt/homebrew/opt/llvm@20/bin` only | **PORTABLE** — `find_tool()` searches env/PATH/llvm-config/common locations | Fixed in working tree, uncommitted |
| `run` relative path | Works | **BROKEN** — `Command::new("file.out")` searches PATH | **FIXED** — `Command::new(&exe)` absolute path in temp dir | Fixed in working tree, uncommitted |
| Top-level `return` | Rejected | **INVALID IR** — `ret %Value` into `void main` | **REJECTED** — semantic error "`return` outside of a function" | Fixed in working tree, uncommitted |
| `break`/`continue` | Work | **NO-OP** — empty match arms | **WORK** — `loop_stack`, rejected outside loop | Fixed in working tree, uncommitted |
| Default args | Work | **GARBAGE** — `defaults` ignored | **WORK** — caller fills missing args from `sig.defaults` | Fixed in working tree, uncommitted |
| Div by zero | Errors | **SILENT** — `inf`/garbage | **ERROR** — `lip_check_zero_int` / `fail("division by zero")` | Fixed in working tree, uncommitted |
| Bool arithmetic | Errors | **SILENT** — `none`/`false` | **ERROR** — `check_not_bool` / "Cannot use booleans in arithmetic" | Fixed in working tree, uncommitted |

### Conclusion on reconciliation
**The earlier reports are accurate for the working-tree state, but they describe uncommitted work.** The repository is not in the state the reports claim, at the git-commit level. The fix is to commit the working tree.

---

## F. Defect Reproduction (against current working tree)

All defects confirmed **FIXED** in `/Users/apple/Documents/Lipogram` working tree. Tests run against `target/release/shakespeare`.

| ID | Defect | Test command | Result | Status |
|----|--------|--------------|--------|--------|
| C-01 | String literal codegen | `printf 'print("hello")\nprint(len("abc"))\nprint("A"+"B")\n' \| shakespeare build -o - && ./out` | `hello` / `3` / `AB`, exit 0 | **FIXED** |
| C-02 | Division/modulo IR | `x=10; y=x/4; print(y); z=x%3; print(z)` | `2.5` / `1`, exit 0 | **FIXED** |
| C-03 | `run` relative path | `shakespeare run program.lip` (relative) | executes correctly, exit 0 | **FIXED** |
| D-04 | Default arguments | `func f(a=5): return a; print(f())` | `5`, exit 0 | **FIXED** |
| D-05 | Memory ownership | `print("x")` in loop; no growth under `leaks` | `lip_release_from_struct` present in IR | **FIXED** (impl.) |
| D-06 | Print comma spacing | `print(1, 2)` vs `print(1,2)` | `1 2` / `12` | **FIXED** |
| D-07 | Bare expression prints | `x = 5; x` (no print) | no output | **FIXED** |
| D-08 | Builtin conversions | `print(string(18))` etc. | `18` / `5` / `5.0` / `true` | **FIXED** |
| D-09 | Multi-arg range | `range(2,6)`, `range(5,0,-1)` | `2 3 4 5` / `5 4 3 2 1` | **FIXED** |
| D-10 | Division by zero | `x = 10 / 0; print(x)` | `runtime error: division by zero`, exit 1 | **FIXED** |
| D-11 | Bool arithmetic | `print(true + 1)` | `runtime error: Cannot use booleans in arithmetic`, exit 1 | **FIXED** |
| D-12 | LLVM tool discovery | `shakespeare build` without LLVM@20 in PATH | `find_tool()` searches PATH/llvm-config/locations | **FIXED** (impl.) |

Also verified working: collections (list/dict/set/tuple), indexing/slicing (incl. negative), string methods (upper/lower/slice/reverse), string interpolation (`${var}`), modules (`import`/`from import`), file I/O (`open`/`read`/`write`/`close`), recursion, break/continue, scope/global.

Unsupported features correctly rejected with clear errors: `try`/`except`, `nonlocal`, nested functions, first-class functions.

---

## G. Test Infrastructure

### Confirmed test count: 415 total, all passing

```
$ cargo test  (in shakespeare/)
test result: ok. 100 passed    — unit tests (lib.rs: lexer, parser, semantic, codegen)
test result: ok. 309 passed    — integration tests (tests/integration_tests.rs)
test result: ok. 6 passed      — benchmark tests (tests/benchmarks.rs)
----------------------------------------------------------
Total: 415 passed, 0 failed
```

### Test categories

| Category | Target | Count | What it verifies |
|----------|--------|-------|------------------|
| Unit | `cargo test --lib` | 100 | Lexer tokens, parser AST shapes, semantic defined/undefined/top-level-return, codegen IR patterns (`add i64`, `lip_div`, `@str1`, `lip_release`, etc.) |
| Integration | `cargo test --test integration_tests` | 309 | **End-to-end**: compile Lipogram to native executable, run it, assert stdout/exit code. Covers variables, arithmetic, comparisons, logical, if/while/for, break/continue, errors, functions (incl. defaults/recursion), scope, strings (incl. interpolation/methods/indexing/slicing), lists/tuples/dicts/sets (incl. methods), collections ops |
| Benchmarks | `cargo test --test benchmarks` | 6 | Compile + run timing for 6 workloads, output verified |

### Test reliability

- Integration tests use `build_file()` then `Command::new(&exe_path)` with **absolute path** — reliable, no PATH-search issue.
- Each test creates a unique temp dir (PID + counter + nanoseconds) and cleans it up via `Drop`.
- `expect_build_error` / `expect_runtime_error` helpers verify non-zero exit and stderr content.
- Benchmarks verify output correctness before accepting timing.
- `lithogram_doctor test` runs all three categories via `cargo test` — confirmed "All checks passed", exit 0.

### Are the tests genuine compiler correctness tests?

**Yes.** The 309 integration tests compile real Lipogram source to native executables and execute them, verifying stdout. This is the most valuable form of compiler testing. The 100 unit tests additionally guard lexer/parser/semantic/codegen internals. Together they provide genuine confidence in the compiler pipeline. (The earlier claim of "309 native tests" is accurate for the integration suite; total is 415 including unit + benchmark.)

### What was NOT tested by this suite

- `try`/`except`/`finally`/`raise` (explicitly deferred — rejected at codegen)
- `nonlocal`, nested functions, first-class functions (deferred)
- Float `range()` with multiple args (documented limitation)
- Python reference comparison (Python scripts deleted in working tree — "Rust-only migration")

---

## H. Environment and LLVM

| Tool | Version | Location | Notes |
|------|---------|----------|-------|
| rustc | 1.97.1 | `/Users/apple/.cargo/bin/rustc` | |
| cargo | 1.97.1 | `/Users/apple/.cargo/bin/cargo` | |
| llvm-config | 23.1.8 (unversioned) / 20.1.8 (@20) | `/opt/homebrew/opt/llvm/bin` / `@20` | llvm@20 is the tested version |
| llc | 20.1.8 | `/opt/homebrew/opt/llvm@20/bin/llc` | NOT on base PATH |
| opt | 20.1.8 | `/opt/homebrew/opt/llvm@20/bin/opt` | NOT on base PATH |
| clang | (system/Xcode) | `/usr/bin/clang` | Used as linker |

### LLVM 20 vs 23 discrepancy (RESOLVED)

- The **old** `cli.rs` (HEAD) hardcoded `/opt/homebrew/opt/llvm@20/bin` (LLVM 20).
- `lithogram_doctor` (old binary) checked `/opt/homebrew/opt/llvm/bin` (LLVM 23) — **mismatch**.
- The **new** `cli.rs::find_tool()` (working tree) searches: `SHAKESPEARE_LLVM_BIN` env var → PATH → `llvm-config --bindir` (llvm-config-21 down to -14) → common Homebrew/Linux/system locations → `/usr/bin` → Xcode CLT. **No hardcoded machine-specific paths.** LLVM 20 and 23 both discoverable.

### Can the project reliably discover LLVM tools?

**Yes** in the working tree. `find_tool()` is robust and portable. `llc` and `clang` are required (error if missing); `opt` is optional (warning if missing, unoptimised IR emitted).

### Build configuration

`shakespeare/.cargo/config.toml` was **simplified** in the working tree (hardcoded Homebrew paths removed). The `build.rs` + `include_bytes!` approach embeds the runtime staticlib in the compiler binary, so `rustc` is only needed at compiler build time (always available with Cargo), not at Lipogram program compile time.

---

## I. Recovery Recommendations

### What should be restored / committed

Everything in the `~/Documents/Lipogram` working tree represents intentional, verified work. **Nothing needs to be reconstructed from scratch.** The recovery is a `git add` + `git commit`:

1. **Commit all fixed source:** `shakespeare/src/{codegen,runtime,cli,semantic,modules,lexer,parser,ast,lib,main}.rs`, `shakespeare/Cargo.toml`, `shakespeare/build.rs`, `shakespeare/tests/`, `shakespeare/.cargo/config.toml`, `shakespeare/src/ir.rs` deletion, `shakespeare/src/optimizer.rs` deletion.
2. **Commit `lithogram_doctor/`** (full source — `Cargo.toml`, `src/*.rs`).
3. **Commit `benchmarks/`** (full source — `Cargo.toml`, `src/main.rs`).
4. **Commit `README.md`, `BENCHMARK_REPORT.md`, `FINAL_PRODUCTION_READINESS_REPORT.md`, `LITHOGRAM_DOCTOR_REPORT.md`, `PROJECT_SIMPLIFICATION_AUDIT.md`**.
5. **Commit `docs/history/`** (9 archived reports — move from root as the simplification audit recommends, or keep at root; either is fine).
6. **Commit `demo.lip`** (fixed version).
7. **Decide on deleted Python files:** `lipogram.py`, `test_lipogram.py`, `benchmark.py`, `benchmark_full.py` are deleted in the working tree (Rust-only migration). Either commit the deletion or restore them. The reports describe this as intentional.

### Proposed commit message

```
feat: commit completed Phase 9 fixes and release preparation

- Fix string literal codegen (@ prefix on global constants)
- Fix division/modulo LLVM IR (runtime lip_div/lip_mod with zero-divisor check)
- Fix shakespeare run relative-path execution (absolute temp-dir path)
- Implement default arguments, multi-arg range, break/continue
- Implement collections, indexing/slicing, string methods, interpolation
- Implement builtin conversions (string/integer/decimal/bool/len)
- Add memory management (lip_retain_from_struct/lip_release_from_struct, scope cleanup)
- Add robust LLVM tool discovery (SHAKESPEARE_LLVM_BIN, PATH, llvm-config)
- Remove dead ir.rs/optimizer.rs stubs and unused dependencies (inkwell, serde, etc.)
- Add lithogram_doctor health-check utility (full source)
- Add benchmarks crate (full source)
- Add 309 integration tests + 6 benchmark tests (415 total, all passing)
- Add README.md and engineering reports
- Rust-only migration: remove Python reference scripts
```

### What should NOT be done

- Do not recreate `lithogram_doctor` or `benchmarks` from guesses — the source exists.
- Do not delete anything in the working tree without review.
- Do not reset Git or checkout another branch (would lose uncommitted work).
- Do not restore `lipogram.py`/`test_lipogram.py` unless the team wants the Python reference back.

---

## J. Recommended Engineering Roadmap

### Immediate (this week) — preserve and verify

1. **Commit the working tree** (as described in Section I). This is the highest priority — all verified work is currently uncommitted.
2. **Run `cargo test` and `lithogram_doctor`** on the committed state to confirm everything passes.
3. **Tag a release candidate** (e.g., `v0.1.0-rc1`) once committed.

### Short-term — release polish (from PROJECT_SIMPLIFICATION_AUDIT phases 1-3)

4. Move historical reports from root to `docs/history/` (or keep; low priority).
5. Simplify `.cargo/config.toml` (already done in working tree — verify).
6. Regenerate `Cargo.lock` after dependency cleanup (already done — inkwell/serde removed).
7. Fix `demo.lip` if it still references unsupported features (reports say fixed — verify).
8. Remove unused `Value::is_heap()` from `runtime.rs` (has `#[allow(dead_code)]`).
9. Consider consolidating similar unit tests (4 `lip_release` tests → 1-2).

### Medium-term — enhancements

10. Implement deferred features: `try`/`except`/`finally`/`raise`, `nonlocal`, nested functions (if desired for v1.0).
11. Add JSON output mode to `lithogram_doctor`.
12. Lazy `range()` (currently materializes full list — memory concern for large ranges).
13. Windows support (LLVM tool discovery doesn't include Windows paths).

### Not recommended

- Do not delete any of the 415 tests.
- Do not reintroduce Python as a build/test dependency.
- Do not reintroduce `inkwell` (verified unused; codegen generates IR text).
- Do not rewrite the compiler architecture — the current pipeline works and is well-tested.

---

## K. Verified Baseline

### What currently works (working tree, confirmed by execution)

- Compiler builds (`cargo build --release`, no warnings, `cargo fmt --check` clean)
- All 415 tests pass (100 unit + 309 integration + 6 benchmark)
- `lithogram_doctor` full health check: all checks pass, exit 0
- End-to-end: `shakespeare build program.lip -o program && ./program` works
- Strings (`@`-prefixed constants), collections, indexing/slicing, methods, interpolation
- Division/modulo with zero-divisor runtime errors
- Default arguments, multi-arg range, break/continue
- Print spacing, bare-expression (no print), builtin conversions
- Modules (`import`/`from import`), file I/O
- Memory management (retain/release, scope cleanup)
- Robust LLVM tool discovery

### What currently fails (working tree)

- `try`/`except`/`finally`/`raise` — clear compile error ("not supported by the native compiler yet")
- `nonlocal` — clear compile error
- Nested function definitions — clear compile error
- First-class functions — clear compile error
- Float `range()` with multiple args — single decimal truncates (documented)

### What remains unknown / uncommitted

- Whether the team wants to keep the Python reference deletion (Rust-only migration)
- Whether to commit everything as one commit or split into logical commits
- Whether to move reports to `docs/history/` or keep at root
- CI/CD configuration (none present)

### Bottom line

The project is **substantially complete and release-ready** in the `~/Documents/Lipogram` working tree. All previously-reported defects are fixed, all 415 tests pass, `lithogram_doctor` and `benchmarks` are complete, and documentation is accurate. The single most important action is to **commit the uncommitted working-tree state** so the fixed code is preserved in git history.