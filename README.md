# Lipogram / Shakespeare

Lipogram is a simple, dynamically-typed, indentation-based programming language.
Shakespeare is its native LLVM compiler written in Rust.

Shakespeare compiles Lipogram source to native executables through LLVM IR.
The project is Rust-only — all testing and benchmarking is done via Cargo.

## Project Status

**Current version:** 0.1.0  
**Release state:** First release candidate  
**Test suite:** 424 tests passing (109 unit + 309 integration + 6 benchmark)

## Repository Layout

```
README.md                      # This file
LICENSE                        # MIT license
demo.lip                       # Example Lipogram program
demo_helper.lipo               # Example module for import testing
BENCHMARK_REPORT.md            # Benchmark methodology and results
FINAL_PRODUCTION_READINESS_REPORT.md  # Release readiness assessment
LIPOGRAM_DOCTOR_REPORT.md     # Doctor architecture and usage
PROJECT_SIMPLIFICATION_AUDIT.md  # Cleanup and simplification audit
docs/history/                  # Archived engineering reports
lipogram_doctor/              # Health-check and verification utility
├── Cargo.toml                 # Rust project configuration
├── Cargo.lock                 # Dependency lock file
├── src/
│   ├── main.rs                # CLI entry point
│   ├── lib.rs                 # Core logic
│   ├── compiler.rs            # Compiler health checks
│   ├── environment.rs         # Environment diagnostics
│   ├── output.rs              # Coloured terminal output
│   └── tests.rs               # Test integration
└── target/                    # Build output (gitignored)
shakespeare/                   # Native LLVM compiler (Rust)
├── Cargo.toml                 # Rust project configuration
├── Cargo.lock                 # Dependency lock file
├── build.rs                   # Build script (compiles runtime)
├── src/
│   ├── main.rs                # CLI entry point
│   ├── lib.rs                 # Library root, compile() pipeline, unit tests
│   ├── cli.rs                 # build/run/check/version commands
│   ├── ast.rs                 # AST definitions
│   ├── lexer.rs               # Tokenizer
│   ├── parser.rs              # Recursive-descent parser
│   ├── semantic.rs            # Semantic analysis
│   ├── codegen.rs             # LLVM IR code generation
│   ├── runtime.rs             # C ABI runtime library
│   ├── modules.rs             # Module resolution/loading
│   ├── diagnostics.rs         # Structured diagnostics
│   ├── tests/
│   │   ├── integration_tests.rs   # Integration tests (native compile + run)
│   │   └── benchmarks.rs          # Performance benchmarks
└── target/                    # Build output (gitignored)
benchmarks/                    # Benchmark suite (Shakespeare vs Python vs Rust)
├── Cargo.toml                 # Rust project configuration
├── Cargo.lock                 # Dependency lock file
└── src/
    └── main.rs                # Benchmark entry point
```

## Building Shakespeare

### Prerequisites

- Rust toolchain (cargo, rustc)
- LLVM toolchain (llc, opt, opt, clang) — tested with LLVM 20 via Homebrew `llvm@20`
- On macOS with Homebrew: `brew install llvm@20`

LLVM tools are discovered dynamically via `SHAKESPEARE_LLVM_BIN`, `PATH`, `llvm-config --bindir`,
and common install locations. No machine-specific paths are hardcoded.

### Build

```bash
cd shakespeare
cargo build --release
```

The compiler binary is produced at `shakespeare/target/release/shakespeare`.

### Build Script

`shakespeare/build.rs` compiles `runtime.rs` as a static library
(`liblipogram_rt.a`) using `rustc --crate-type=staticlib`. This library is
embedded in the compiler binary via `include_bytes!`, so compiling Lipogram
programs never requires `rustc` at compile time.

## Using Shakespeare

### Commands

```bash
shakespeare build <file.lip> [--output out]
shakespeare run <file.lip>
shakespeare check <file.lip>
shakespeare version
shakespeare help
```

### Examples

```bash
# Compile to a native executable
shakespeare build program.lip -o program
./program

# Build and run in one step
shakespeare run program.lip

# Check for errors without producing an executable
shakespeare check program.lip

# Show version information
shakespeare version
```

## Language Syntax

Lipogram is an indentation-based, dynamically-typed language inspired by Python.

### Variables and Types

```lipogram
x = 42              # integer
y = 3.14            # decimal
name = "Alex"       # string
active = true       # boolean
nothing = none      # none

# Dynamic typing — type changes on reassignment
x = 42
x = "hello"
```

### Operators

```lipogram
# Arithmetic
print(10 + 5)       # 15
print(10 - 3)       # 7
print(4 * 3)        # 12
print(10 / 4)       # 2.5 (always decimal)
print(10 % 3)       # 1 (floor modulo)
print(2 ** 10)      # 1024

# Comparisons
print(5 == 5)       # true
print(5 != 3)       # true
print(10 > 5)       # true
print(3 < 5)        # true
print(5 >= 5)       # true
print(3 <= 4)       # true

# Logical
print(true and false)   # false
print(false or true)    # true
print(not true)         # false

# Identity and membership
print(None is None)     # true
print("ell" in "hello") # true

# String concatenation
print("Hello " + "World")   # Hello World

# String repetition
print("ab" * 3)             # ababab
```

### Control Flow

```lipogram
# if / elif / else
if age >= 18:
    print("Adult")
elif age >= 13:
    print("Teenager")
else:
    print("Child")

# while loop
count = 0
while count < 3:
    print(count)
    count = count + 1

# for loop (over range)
for i in range(3):
    print(i)

# break / continue
for i in range(10):
    if i == 3:
        break
    if i % 2 == 0:
        continue
    print(i)
```

### Functions

```lipogram
func add(a, b):
    return a + b

func greet(name, greeting = "Hello"):
    return greeting + " " + name

print(add(2, 3))           # 5
print(greet("Alex"))       # Hello Alex
print(greet("Sam", "Hi"))  # Hi Sam

# Recursion
func fact(n):
    if n <= 1:
        return 1
    return n * fact(n - 1)

print(fact(5))             # 120
```

### Collections

```lipogram
# Lists
nums = [1, 2, 3]
print(len(nums))           # 3
print(nums[0])             # 1
print(nums[-1])            # 3
print(nums[1:3])           # [2, 3]
nums[0] = 9                # item assignment

# Dictionaries
d = {"a": 1, "b": 2}
print(d["a"])              # 1
d["c"] = 3                 # item assignment

# Sets
s = {1, 2, 2, 3}
print(len(s))              # 3

# Tuples
t = (10, 20, 30)
print(t[0])                # 10
```

### Strings

```lipogram
s = "Hello"
print(len(s))              # 5
print(s[0])                # H
print(s[1:4])              # ell
print(s.upper())           # HELLO
print(s.lower())           # hello
print(s.strip())           # Hello
print("Name is ${name}")   # interpolation
```

### Built-in Functions

| Builtin | Description |
|---------|-------------|
| `print(...)` | Print values to stdout |
| `len(x)` | Length of string, list, tuple, dict, or set |
| `string(x)` | Convert to string |
| `integer(x)` | Convert to integer |
| `decimal(x)` | Convert to decimal |
| `bool(x)` | Convert to boolean |
| `range(n)` | Range from 0 to n-1 |
| `range(start, stop)` | Range from start to stop-1 |
| `range(start, stop, step)` | Range with step |
| `input(prompt)` | Read a line from stdin |
| `pow(a, b)` | Exponentiation |

### Modules

Lipogram supports importing `.lipo` modules:

```lipogram
# helper.lipo
PI = 3.14159
func add(a, b):
    return a + b

# main.lip
import helper
print(helper.add(2, 3))
print(helper.PI)

# Or import specific names
from helper import add, PI
print(add(4, 5))
print(PI)

# Or with aliases
import helper as h
from helper import add as plus
```

### Error Handling

Lipogram provides clear error messages for common mistakes:

```
shakespeare: program.lip: 3:5: error: Undefined variable 'foo'
shakespeare: program.lip: 1:1: error: division by zero
shakespeare: program.lip: 1:1: error: 'x' is not callable
shakespeare: program.lip: 1:1: error: Module not found: nope
```

### Unsupported Features (Deferred for First Release)

The following features are not implemented. Using them will produce a clear compiler error:

- `try` / `except` / `finally` / `raise`
- `nonlocal`
- Nested function definitions
- First-class functions (functions as values)
- Float arguments to `range()` with multiple arguments (single decimal argument truncates to integer)
- Collection `.format()` printing
- Unreachable code after `return` (rejected at compile time)

## Platform Support

| Platform | Status | Notes |
|----------|--------|-------|
| macOS (Apple Silicon) | ✅ Tested | Full verification: build, test, run, benchmarks |
| macOS (Intel) | ⚠️ Untested | Should work with Homebrew LLVM; paths discovered dynamically |
| Linux ARM64 / x86-64 | ⚠️ Untested | Dynamic LLVM discovery; links with `-lpthread -ldl -lm` |
| Windows ARM64 / x86-64 | ❌ Not supported | No Windows CI or testing |

Cross-platform support is claimed only where tested: macOS Apple Silicon.

## Testing

All testing is done via Rust/Cargo:

```bash
# Run all tests (unit + integration + benchmarks)
cd shakespeare
cargo test

# Run unit tests only
cargo test --lib

# Run integration tests only
cargo test --test integration_tests

# Run benchmark tests (also shows timing information)
cargo test --test benchmarks -- --nocapture

# Check formatting
cargo fmt --check

# Check for compiler warnings
cargo check

# Build release binary
cargo build --release
```

Test coverage:
- Unit tests: 109 (lexer, parser, semantic, codegen)
- Integration tests: 309 (native compile + run, verifying stdout and exit codes)
- Benchmark tests: 6 (performance measurements)
- **Total: 424 tests, all passing**

Integration tests compile actual `.lip` programs to native executables, execute them,
and verify stdout, stderr, and exit codes. Invalid programs and edge cases are tested
to ensure clear error messages.

## lipogram_doctor — Health-Check Utility

`lipogram_doctor` is Lipogram's Rust-native health-check and verification utility.
It provides environment diagnostics, compiler health checks, and integration with
the existing test suite under one clean interface.

### Building

```bash
cd lipogram_doctor
cargo build --release
```

The binary is produced at `lipogram_doctor/target/release/lipogram_doctor`.

### Commands

| Command | Description |
|---------|-------------|
| `lipogram_doctor` | Full health check (environment, compiler, tests) |
| `lipogram_doctor check` | Same as default — comprehensive health check |
| `lipogram_doctor test` | Run all existing test suites |
| `lipogram_doctor test --category unit` | Run only unit tests |
| `lipogram_doctor test --category integration` | Run only integration tests |
| `lipogram_doctor test --category benchmarks` | Run only benchmark tests |
| `lipogram_doctor benchmarks` | Run benchmark workloads separately |
| `lipogram_doctor --help` | Show help |
| `lipogram_doctor --version` | Show version |
| `lipogram_doctor --no-colour` | Disable coloured output |

### What It Checks

**Environment:**
- Rust installation (`rustc`, `cargo`)
- LLVM toolchain (`llvm-config`, `opt`, `llc`, `clang`)
- Project files (shakespeare crate source)
- Shakespeare build (`cargo check`)

**Compiler:**
- Shakespeare binary availability
- Version output
- Native compilation
- Runtime execution
- Runtime errors (division by zero detection)
- Exit codes (non-zero on build failure)
- Temporary file cleanup

**Tests:** All 424 tests (unit + integration + benchmarks)

### Exit Codes

- `0` — All checks passed (or warnings only)
- `1` — One or more checks failed

## Benchmarks

The `benchmarks/` crate compares Shakespeare against Python and optimised Rust
across equivalent workloads. Compilation and execution are measured separately.

Results are documented in `BENCHMARK_REPORT.md`.

**Honest assessment:** Shakespeare is **1.06x to 7.25x faster than Python**
for execution across all workloads, and **0.14x to 1.03x as fast as Rust**
(within 3% for string operations). Shakespeare does not outperform Rust overall
— this is expected for a first-release native compiler compared to a mature
optimising compiler.

Cross-platform performance claims are based on macOS Apple Silicon testing:
- Shakespeare is 1.06x to 7.25x faster than Python across all benchmark workloads.
- Shakespeare is 0.14x to 1.03x as fast as Rust (within 3% for string operations).
- These measurements were obtained on macOS Apple Silicon; performance on other
  platforms has not been verified.

## Known Limitations

| Limitation | Impact | Workaround |
|------------|--------|------------|
| Float `range()` with multiple args | `range(1.0, 3.0)` works; `range(2.0)` truncates to `range(2)` | Use integer arguments or convert with `integer()` |
| Collection `.format()` printing | `print([1,2,3])` shows `none` | Iterate and print elements individually |
| `try`/`except`/`finally`/`raise` not supported | Clear error at compile time | Use `if` checks for error handling |
| `nonlocal` not supported | Clear error at compile time | Use module-level variables |
| Nested function definitions not supported | Clear error at compile time | Refactor to module level |
| First-class functions not supported | Clear error at compile time | Call functions directly |
| Unreachable code after `return` | Rejected at compile time | Restructure code to avoid unreachable statements |
| LLVM toolchain required | `llc`, `opt`, `clang` needed | Install via Homebrew or system package manager |
| Reference counting not thread-safe | Single-threaded only | No concurrency support yet |

## Development

### Building Shakespeare

```bash
cd shakespeare
cargo build --release
```

### Building lipogram_doctor

```bash
cd lipogram_doctor
cargo build --release
```

### Running the Doctor

```bash
# Full health check
lipogram_doctor

# Run all tests
lipogram_doctor test

# Run unit tests only
lipogram_doctor test --category unit

# Run integration tests only
lipogram_doctor test --category integration

# Run benchmarks separately
lipogram_doctor benchmarks

# Check formatting
cargo fmt --check

# Run all tests via Cargo
cd shakespeare
cargo test
```

### Contributing

Contributions are welcome. Please:

1. Fork the repository and create a feature branch from `main`.
2. Make your changes and verify with `cargo fmt --check`, `cargo check`, and `cargo test`.
3. Ensure `lipogram_doctor` passes all checks.
4. Update documentation if your change affects user-facing behavior.
5. Submit a pull request with a clear description of the change.

All pull requests must maintain or improve test coverage. Do not reduce the number of
passing tests or weaken existing assertions.

## License

MIT License. See LICENSE file for details.
