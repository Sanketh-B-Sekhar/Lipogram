# LITHOGRAM_DOCTOR_REPORT

**Project:** Lipogram / Shakespeare
**Tool:** lithogram_doctor (v0.1.0)
**Location:** `/Users/apple/Documents/Lipogram/lithogram_doctor/`

---

## 1. Architecture Chosen

lithogram_doctor is implemented as a **standalone Rust crate** at the repository root level,
path-depending on the `shakespeare` library crate. It is **not** a subcommand of the
`shakespeare` compiler binary, keeping the two tools cleanly separated:

- **`shakespeare`** — the Lipogram compiler (build, run, check, version commands)
- **`lithogram_doctor`** — the health-check and verification utility

### Rationale

A standalone executable avoids coupling the diagnostic tool to the compiler's runtime
and binary. The doctor only needs the `shakespeare` library as a path dependency to
locate the compiler binary and verify project files. It shells out to `cargo test` for
test execution rather than reimplementing any tests.

### Crate Structure

```
lithogram_doctor/
├── Cargo.toml
├── src/
│   ├── main.rs         # CLI entry point (clap)
│   ├── lib.rs          # Core logic: run_health_check, run_tests, run_benchmarks
│   ├── compiler.rs     # Compiler health checks (7 checks)
│   ├── environment.rs  # Environment diagnostics (9 checks)
│   ├── output.rs       # Coloured terminal output (NO_COLOR support)
│   └── tests.rs        # Test integration (cargo test wrapper)
└── target/             # Build output (gitignored)
```

---

## 2. Files Created

| File | Purpose |
|------|---------|
| `lithogram_doctor/Cargo.toml` | Package manifest, clap dependency, path dep on shakespeare |
| `lithogram_doctor/src/main.rs` | CLI entry point with subcommands: check, test, benchmarks |
| `lithogram_doctor/src/lib.rs` | Core logic: run_health_check(), run_tests(), run_benchmarks() |
| `lithogram_doctor/src/environment.rs` | 9 environment diagnostics (Rust, Cargo, LLVM tools, project files, build) |
| `lithogram_doctor/src/compiler.rs` | 7 compiler health checks (binary, version, compile, run, errors, exit codes, cleanup) |
| `lithogram_doctor/src/output.rs` | Coloured terminal output with NO_COLOR/FORCE_COLOR support |
| `lithogram_doctor/src/tests.rs` | Test integration: runs `cargo test` for unit/integration/benchmarks |

### Files Modified

| File | Change |
|------|--------|
| `README.md` | Added lithogram_doctor section (installation, commands, checks, example output, exit codes); updated repository layout tree |

### Files NOT Modified

- No existing shakespeare source files were modified
- No existing tests were modified, deleted, or weakened
- No existing documentation was deleted
- No commits, pushes, or tags were made

---

## 3. Test Integration Strategy

lithogram_doctor **reuses** the existing 415-test suite via `cargo test` — it does not
reimplement any tests. Categories map directly to existing test targets:

| Category | Test Target | Test Count | Description |
|----------|-------------|------------|-------------|
| `unit` | `cargo test --lib` | 100 | Lexer, parser, semantic, codegen unit tests in `shakespeare/src/lib.rs` |
| `integration` | `cargo test --test integration_tests` | 309 | Native compile + run tests in `shakespeare/tests/integration_tests.rs` |
| `benchmarks` | `cargo test --test benchmarks` | 6 | Performance benchmarks in `shakespeare/tests/benchmarks.rs` |
| `all` | All three targets | 415 | Complete test suite |

### Design Principles

- **No test duplication:** Existing tests are invoked via `cargo test`, not copied.
- **No test weakening:** All 415 tests run unchanged.
- **Correctness separate from benchmarks:** The `test` command runs all categories including benchmarks; the `benchmarks` command runs benchmarks only with `--nocapture` for timing output.
- **Conditional execution:** Tests that depend on LLVM tools are handled by the existing test infrastructure (they are already conditional in the source).

---

## 4. Diagnostic Checks

### Environment Checks (9)

| Check | Type | What It Verifies |
|-------|------|------------------|
| Rust installation | Required | `rustc --version` succeeds |
| Cargo | Required | `cargo --version` succeeds |
| rustc compiler | Required | `rustc --version` succeeds |
| LLVM tool: llvm-config | Optional | Found via SHAKESPEARE_LLVM_BIN, PATH, llvm-config --bindir, or common locations |
| LLVM tool: opt | Optional | Same discovery strategy; warning if missing |
| LLVM tool: llc | Required | Same discovery strategy; error if missing |
| LLVM tool: clang | Required | Same discovery strategy; error if missing |
| Project files | Required | All essential shakespeare source files exist |
| Shakespeare build | Required | `cargo check` passes on shakespeare crate |

### LLVM Tool Discovery Strategy

1. `SHAKESPEARE_LLVM_BIN` environment variable (explicit override)
2. `PATH` search
3. `llvm-config --bindir` (queries llvm-config for its bindir)
4. Common install locations: Homebrew (`/opt/homebrew/opt/llvm*/bin`), Linux (`/usr/lib/llvm-*/bin`), system paths

**No hardcoded machine-specific paths** — all discovery is dynamic and portable.

### Compiler Health Checks (7)

| Check | Type | What It Verifies |
|-------|------|------------------|
| Shakespeare compiler | Required | Binary exists at `target/release/shakespeare` or can be built |
| Shakespeare version | Required | `shakespeare version` outputs version info |
| Native compilation | Required | Compile `x = 42\nprint(x)\n` to native executable |
| Runtime execution | Required | Execute `fact(5)` = 120 from compiled binary |
| Runtime errors | Required | Division by zero produces non-zero exit + error message |
| Exit codes | Required | Non-zero exit code on build failure |
| Temporary file cleanup | Required | No stray temp directories after build+run |

### Test Categories

| Category | What It Runs |
|----------|--------------|
| `unit` | `cargo test --lib` (100 unit tests) |
| `integration` | `cargo test --test integration_tests` (309 tests) |
| `benchmarks` | `cargo test --test benchmarks` (6 tests) |
| `all` | All three categories (415 tests) |

---

## 5. Available Commands

| Command | Behavior |
|---------|----------|
| `lithogram_doctor` | Full health check: environment + compiler + tests |
| `lithogram_doctor check` | Same as default (comprehensive) |
| `lithogram_doctor test` | Run all test categories (unit + integration + benchmarks) |
| `lithogram_doctor test -c unit` | Run only unit tests |
| `lithogram_doctor test -c integration` | Run only integration tests |
| `lithogram_doctor test -c benchmarks` | Run only benchmarks |
| `lithogram_doctor test -c all` | Run all test categories |
| `lithogram_doctor benchmarks` | Run benchmarks only with `--nocapture` timing output |
| `lithogram_doctor --help` | Show help |
| `lithogram_doctor --version` | Show version |
| `lithogram_doctor --no-colour` | Disable coloured output |

---

## 6. Exit-Code Behaviour

| Exit Code | Meaning |
|-----------|---------|
| `0` | All checks passed (environment OK, compiler OK, tests passed) |
| `1` | One or more checks failed (environment, compiler, or tests) |

Warnings (e.g., optional LLVM tool `opt` missing) do not cause non-zero exit codes.
Errors (missing required tools, failed compilation, failed tests) cause exit code 1.

---

## 7. Benchmark Integration

Benchmarks are **separate from correctness tests**:

- The `test` command includes benchmarks as one of its categories (run via `cargo test --test benchmarks`)
- The dedicated `benchmarks` command runs benchmarks with `--nocapture` to display timing output
- Benchmark workloads are unchanged from the existing `shakespeare/tests/benchmarks.rs`
- All 6 benchmarks verify output correctness in addition to measuring performance:
  - `bench_integer_loop` — 100000-iteration integer accumulation
  - `bench_nested_loop` — nested loop with 100x100 iterations
  - `bench_decimal_loop` — 100000-iteration decimal accumulation
  - `bench_fib_recursive` — recursive fib(20)
  - `bench_fib_iterative` — iterative fib(30)
  - `bench_function_call_overhead` — 100000 function calls

A normal `lithogram_doctor` health check runs benchmarks as part of the test suite.
They complete quickly (< 1 second each) and do not significantly delay the health check.

---

## 8. Platform Considerations

- **macOS:** Full support. LLVM tools discovered via Homebrew paths, PATH, or llvm-config. macOS-specific SDK path handling in compiler checks.
- **Linux:** Full support. LLVM tools discovered via `/usr/lib/llvm-*/bin`, `/usr/bin`, PATH, or llvm-config. Links with `-lpthread -ldl -lm`.
- **Windows:** Not tested. The discovery strategy includes `/usr/bin` and common paths but Windows paths are not included. `clang` is used as the linker on all platforms.
- **No hardcoded paths:** All LLVM tool discovery uses dynamic strategies (env var, PATH, llvm-config, common locations). No machine-specific paths are hardcoded.
- **No Python:** lithogram_doctor is 100% Rust/Cargo. No Python dependencies or scripts.

---

## 9. Actual Verification Results

All verification performed on `/Users/apple/Documents/Lipogram`:

### Build

```
cargo build --release  →  PASS (lithogram_doctor v0.1.0)
```

### Full Health Check (`lithogram_doctor`)

```
Environment:
  ✓ Rust installation       OK
  ✓ Cargo                   OK
  ✓ rustc compiler          OK
  ✓ LLVM tool: llvm-config  OK
  ✓ LLVM tool: opt          OK
  ✓ LLVM tool: llc          OK
  ✓ LLVM tool: clang        OK
  ✓ Project files           OK
  ✓ Shakespeare build       OK

Compiler:
  ✓ Shakespeare compiler    OK
  ✓ Shakespeare version     OK
  ✓ Native compilation      OK
  ✓ Runtime execution       OK (factorial(5) = 120)
  ✓ Runtime errors          OK (division by zero detected)
  ✓ Exit codes              OK
  ✓ Temporary file cleanup  OK

Tests:
  ✓ unit        PASS (100 tests)
  ✓ integration PASS (309 tests)
  ✓ benchmarks  PASS (6 tests)

Final result: All checks passed.
Exit code: 0
```

### Individual Commands

| Command | Exit Code | Result |
|---------|-----------|--------|
| `lithogram_doctor` | 0 | All checks passed |
| `lithogram_doctor check` | 0 | All checks passed |
| `lithogram_doctor test` | 0 | All 415 tests passed |
| `lithogram_doctor test -c unit` | 0 | 100 unit tests passed |
| `lithogram_doctor test -c integration` | 0 | 309 integration tests passed |
| `lithogram_doctor test -c benchmarks` | 0 | 6 benchmarks passed |
| `lithogram_doctor benchmarks` | 0 | All 6 benchmarks completed with timing |
| `lithogram_doctor --help` | 0 | Help displayed |
| `lithogram_doctor --version` | 0 | Version displayed |
| `lithogram_doctor --no-colour` | 0 | Plain output, all checks passed |

### Existing Test Suite Verification

All 415 existing tests remain unchanged and pass through lithogram_doctor:
- 100 unit tests (lexer, parser, semantic, codegen)
- 309 integration tests (native compile + run)
- 6 benchmark tests (performance)

No tests were deleted, modified, or weakened.

---

## 10. Known Limitations

| Limitation | Impact | Mitigation |
|------------|--------|------------|
| `CARGO_MANIFEST_DIR` not set when running installed binary directly | `project_root()` falls back to walking up from cwd looking for `shakespeare/` directory | Works correctly when run from any directory within the project |
| Windows platform not tested | LLVM tool discovery may not find tools on Windows | Discovery strategy is extensible; Windows paths can be added |
| No JSON output mode | Cannot easily parse results programmatically | Output is human-readable text; can be enhanced later |
| Benchmarks run once without warmup | Timing results may have variance | Noted in existing benchmark code; acceptable for first release |
| `lithogram_doctor` is a separate workspace | Not part of the `shakespeare` workspace Cargo.toml | Can be built independently; future workspace integration possible |

---

## 11. Non-Negotiable Rules Compliance

| Rule | Status |
|------|--------|
| Preserve all existing meaningful tests | ✅ All 415 tests run unchanged |
| Do not reduce test coverage | ✅ Coverage unchanged |
| Do not remove tests simply because they pass | ✅ No tests removed |
| Do not introduce Python dependencies | ✅ 100% Rust/Cargo |
| Do not hardcode machine-specific LLVM paths | ✅ Dynamic discovery via env/PATH/llvm-config/common locations |
| Do not modify global system configuration | ✅ No system files modified |
| Do not introduce unnecessary dependencies | ✅ Only `clap` (CLI) + `shakespeare` (path dep) |
| Do not redesign Shakespeare unnecessarily | ✅ Shakespeare source unchanged |
| Do not commit | ✅ No commits made |
| Do not push | ✅ No pushes made |
| Do not create tags | ✅ No tags created |
| Do not publish | ✅ No publishing done |
| Preserve all existing uncommitted work | ✅ All existing files untouched |

---

## 12. Future Enhancements (Not Implemented)

- JSON output mode for programmatic consumption
- `--verbose` flag for detailed test output
- `--llvm-bin` override flag (currently uses `SHAKESPEARE_LLVM_BIN` env var only)
- Integration with CI/CD pipelines (GitHub Actions, etc.)
- Windows LLVM tool discovery paths