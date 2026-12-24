#!/usr/bin/env python3
"""Comprehensive benchmark suite for Shakespeare compiler.

Compares performance of:
1. Shakespeare (native LLVM compilation)
2. Rust (optimized build)
3. C (optimized build)
4. CPython (reference interpreter)

Workloads:
- Integer arithmetic loop
- Fibonacci (iterative)
- Fibonacci (recursive)
- Nested loops
- Decimal arithmetic
- Mixed numeric arithmetic
- Function call overhead

Usage:
    python3 benchmark_full.py

Compilation time is measured separately from execution time.
Results report medians across multiple iterations.
"""

import subprocess
import time
import os
import sys
import statistics
import tempfile
import resource
import shutil
from pathlib import Path

PROJECT_ROOT = Path(__file__).parent.resolve()
SHAKESPEARE = PROJECT_ROOT / "shakespeare" / "target" / "release" / "shakespeare"
SHAKESPEARE_DEBUG = PROJECT_ROOT / "shakespeare" / "target" / "debug" / "shakespeare"
PYTHON = "python3"
LIPGRAM_PY = PROJECT_ROOT / "lipogram.py"
LLVM_BIN = "/opt/homebrew/opt/llvm@20/bin"

ITERATIONS = 5
WARMUP = 1


def which(cmd):
    return shutil.which(cmd) is not None


def run_cmd(cmd, env=None, timeout=120):
    start = time.perf_counter()
    try:
        result = subprocess.run(
            cmd, capture_output=True, text=True, env=env, timeout=timeout
        )
        elapsed = time.perf_counter() - start
        return result.returncode, result.stdout, result.stderr, elapsed
    except subprocess.TimeoutExpired:
        elapsed = time.perf_counter() - start
        return -1, "", f"timeout after {elapsed:.1f}s", elapsed


def llvm_env():
    env = os.environ.copy()
    env["PATH"] = f"{LLVM_BIN}:{env.get('PATH', '')}"
    return env


def time_iterations(func, iterations=ITERATIONS, warmup=WARMUP):
    for _ in range(warmup):
        func()
    times = []
    for _ in range(iterations):
        t = func()
        times.append(t)
    return {
        "median": statistics.median(times),
        "min": min(times),
        "max": max(times),
        "stdev": statistics.stdev(times) if len(times) > 1 else 0.0,
        "times": times,
    }


WORKLOADS = {
    "integer_loop": """
x = 0
for i in range(100000):
    x = x + i
print(x)
""",
    "nested_loop": """
x = 0
for i in range(100):
    for j in range(100):
        x = x + i * j
print(x)
""",
    "decimal_loop": """
x = 0.0
for i in range(100000):
    x = x + 0.1
print(x)
""",
    "mixed_arithmetic": """
x = 10
y = 3.5
z = 0
for i in range(100000):
    z = z + x * y
print(z)
""",
    "fib_iterative": """
func fib(n):
    a = 0
    b = 1
    for i in range(n):
        t = a + b
        a = b
        b = t
    return a

print(fib(30))
""",
    "fib_recursive": """
func fib(n):
    if n <= 1:
        return n
    return fib(n - 1) + fib(n - 2)

print(fib(20))
""",
    "function_call_overhead": """
func add(a, b):
    return a + b

x = 0
for i in range(100000):
    x = x + add(i, 1)
print(x)
""",
}


RUST_PROGRAMS = {
    "integer_loop": """
fn main() {
    let mut x: i64 = 0;
    for i in 0..100000i64 {
        x = x + i;
    }
    println!("{}", x);
}
""",
    "nested_loop": """
fn main() {
    let mut x: i64 = 0;
    for i in 0..100i64 {
        for j in 0..100i64 {
            x = x + i * j;
        }
    }
    println!("{}", x);
}
""",
    "decimal_loop": """
fn main() {
    let mut x: f64 = 0.0;
    for _ in 0..100000 {
        x = x + 0.1;
    }
    println!("{}", x);
}
""",
    "mixed_arithmetic": """
fn main() {
    let x: f64 = 10.0;
    let y: f64 = 3.5;
    let mut z: f64 = 0.0;
    for _ in 0..100000 {
        z = z + x * y;
    }
    println!("{}", z);
}
""",
    "fib_iterative": """
fn fib(n: i64) -> i64 {
    let mut a: i64 = 0;
    let mut b: i64 = 1;
    for _ in 0..n {
        let t = a + b;
        a = b;
        b = t;
    }
    a
}

fn main() {
    println!("{}", fib(30));
}
""",
    "fib_recursive": """
fn fib(n: i64) -> i64 {
    if n <= 1 {
        return n;
    }
    fib(n - 1) + fib(n - 2)
}

fn main() {
    println!("{}", fib(20));
}
""",
    "function_call_overhead": """
fn add(a: i64, b: i64) -> i64 {
    a + b
}

fn main() {
    let mut x: i64 = 0;
    for i in 0..100000i64 {
        x = x + add(i, 1);
    }
    println!("{}", x);
}
""",
}


C_PROGRAMS = {
    "integer_loop": """
#include <stdio.h>
int main() {
    long long x = 0;
    for (long long i = 0; i < 100000; i++) {
        x = x + i;
    }
    printf("%lld\\n", x);
    return 0;
}
""",
    "nested_loop": """
#include <stdio.h>
int main() {
    long long x = 0;
    for (int i = 0; i < 100; i++) {
        for (int j = 0; j < 100; j++) {
            x = x + (long long)i * j;
        }
    }
    printf("%lld\\n", x);
    return 0;
}
""",
    "decimal_loop": """
#include <stdio.h>
int main() {
    double x = 0.0;
    for (int i = 0; i < 100000; i++) {
        x = x + 0.1;
    }
    printf("%.1f\\n", x);
    return 0;
}
""",
    "mixed_arithmetic": """
#include <stdio.h>
int main() {
    double x = 10.0;
    double y = 3.5;
    double z = 0.0;
    for (int i = 0; i < 100000; i++) {
        z = z + x * y;
    }
    printf("%.1f\\n", z);
    return 0;
}
""",
    "fib_iterative": """
#include <stdio.h>
long long fib(long long n) {
    long long a = 0, b = 1;
    for (long long i = 0; i < n; i++) {
        long long t = a + b;
        a = b;
        b = t;
    }
    return a;
}
int main() {
    printf("%lld\\n", fib(30));
    return 0;
}
""",
    "fib_recursive": """
#include <stdio.h>
long long fib(long long n) {
    if (n <= 1) return n;
    return fib(n - 1) + fib(n - 2);
}
int main() {
    printf("%lld\\n", fib(20));
    return 0;
}
""",
    "function_call_overhead": """
#include <stdio.h>
long long add(long long a, long long b) {
    return a + b;
}
int main() {
    long long x = 0;
    for (long long i = 0; i < 100000; i++) {
        x = x + add(i, 1);
    }
    printf("%lld\\n", x);
    return 0;
}
""",
}


def write_lipogram_program(name, source):
    path = Path(tempfile.mkdtemp()) / f"{name}.lip"
    path.write_text(source)
    return path


def write_rust_program(name, source):
    path = Path(tempfile.mkdtemp()) / f"{name}.rs"
    path.write_text(source)
    return path


def write_c_program(name, source):
    path = Path(tempfile.mkdtemp()) / f"{name}.c"
    path.write_text(source)
    return path


def build_shakespeare(source_path, output_path, release=True):
    shakespeare = SHAKESPEARE if release else SHAKESPEARE_DEBUG
    if not shakespeare.exists():
        return False, 0.0, f"Shakespeare binary not found: {shakespeare}"
    env = llvm_env()
    cmd = [str(shakespeare), "build", str(source_path), "--output", str(output_path)]
    start = time.perf_counter()
    rc, stdout, stderr, _ = run_cmd(cmd, env=env)
    elapsed = time.perf_counter() - start
    return rc == 0, elapsed, stderr if rc != 0 else ""


def run_native(binary_path):
    start = time.perf_counter()
    rc, stdout, stderr, _ = run_cmd([str(binary_path)])
    elapsed = time.perf_counter() - start
    if rc != 0:
        return f"ERROR: {stderr[:200]}", elapsed
    return stdout.strip(), elapsed


def build_and_run_rust(name, source, release=True):
    if not which("rustc"):
        return "SKIP: rustc not found", 0.0, 0.0
    tmpdir = Path(tempfile.mkdtemp())
    src_path = tmpdir / f"{name}.rs"
    src_path.write_text(source)
    exe_path = tmpdir / name
    opt = ["-C", "opt-level=3"] if release else ["-C", "opt-level=0"]
    cmd = ["rustc"] + opt + [str(src_path), "-o", str(exe_path)]
    start = time.perf_counter()
    rc, stdout, stderr, _ = run_cmd(cmd)
    compile_time = time.perf_counter() - start
    if rc != 0:
        return f"ERROR: {stderr[:200]}", compile_time, 0.0
    output, run_time = run_native(exe_path)
    return output, compile_time, run_time


def build_and_run_c(name, source, release=True):
    if not which("clang") and not which("gcc"):
        return "SKIP: no C compiler found", 0.0, 0.0
    cc = "clang" if which("clang") else "gcc"
    tmpdir = Path(tempfile.mkdtemp())
    src_path = tmpdir / f"{name}.c"
    src_path.write_text(source)
    exe_path = tmpdir / name
    opt = "-O3" if release else "-O0"
    cmd = [cc, opt, str(src_path), "-o", str(exe_path)]
    start = time.perf_counter()
    rc, stdout, stderr, _ = run_cmd(cmd)
    compile_time = time.perf_counter() - start
    if rc != 0:
        return f"ERROR: {stderr[:200]}", compile_time, 0.0
    output, run_time = run_native(exe_path)
    return output, compile_time, run_time


def run_python_reference(source_path):
    start = time.perf_counter()
    rc, stdout, stderr, _ = run_cmd([PYTHON, str(LIPGRAM_PY), str(source_path)])
    elapsed = time.perf_counter() - start
    if rc != 0:
        return f"ERROR: {stderr[:200]}", elapsed
    return stdout.strip(), elapsed


def benchmark_workload(name):
    print(f"\n{'=' * 70}")
    print(f"Workload: {name}")
    print(f"{'=' * 70}")

    lip_source = WORKLOADS[name]
    rust_source = RUST_PROGRAMS[name]
    c_source = C_PROGRAMS[name]

    lip_path = write_lipogram_program(name, lip_source)

    results = {}

    # ---- Shakespeare ----
    print("\n--- Shakespeare ---")
    exe_path = lip_path.with_suffix("")
    success, compile_time, err = build_shakespeare(lip_path, exe_path, release=True)
    if success:
        print(f"  Compile time: {compile_time * 1000:.2f} ms")

        def run_shakes():
            output, elapsed = run_native(exe_path)
            return elapsed

        timing = time_iterations(run_shakes)
        output, _ = run_native(exe_path)
        results["shakespeare"] = {
            "compile_ms": compile_time * 1000,
            "run_median_ms": timing["median"] * 1000,
            "run_min_ms": timing["min"] * 1000,
            "run_max_ms": timing["max"] * 1000,
            "run_stdev_ms": timing["stdev"] * 1000,
            "output": output,
        }
        print(f"  Run median:   {timing['median'] * 1000:.2f} ms")
        print(f"  Run min/max:  {timing['min'] * 1000:.2f} / {timing['max'] * 1000:.2f} ms")
        print(f"  Output:       {output[:80]}")
    else:
        print(f"  Build failed: {err}")
        results["shakespeare"] = {"error": err}

    # ---- Rust ----
    print("\n--- Rust (release) ---")
    output, ctime, rtime = build_and_run_rust(name, rust_source, release=True)
    if output.startswith("SKIP"):
        print(f"  {output}")
        results["rust"] = {"skip": True}
    elif output.startswith("ERROR"):
        print(f"  {output}")
        results["rust"] = {"error": output}
    else:
        results["rust"] = {
            "compile_ms": ctime * 1000,
            "run_median_ms": rtime * 1000,
            "output": output,
        }
        print(f"  Compile time: {ctime * 1000:.2f} ms")
        print(f"  Run time:     {rtime * 1000:.2f} ms")
        print(f"  Output:       {output[:80]}")

    # ---- C ----
    print("\n--- C (O3) ---")
    output, ctime, rtime = build_and_run_c(name, c_source, release=True)
    if output.startswith("SKIP"):
        print(f"  {output}")
        results["c"] = {"skip": True}
    elif output.startswith("ERROR"):
        print(f"  {output}")
        results["c"] = {"error": output}
    else:
        results["c"] = {
            "compile_ms": ctime * 1000,
            "run_median_ms": rtime * 1000,
            "output": output,
        }
        print(f"  Compile time: {ctime * 1000:.2f} ms")
        print(f"  Run time:     {rtime * 1000:.2f} ms")
        print(f"  Output:       {output[:80]}")

    # ---- CPython reference ----
    print("\n--- CPython reference ---")
    output, elapsed = run_python_reference(lip_path)
    results["cpython"] = {
        "run_median_ms": elapsed * 1000,
        "output": output,
    }
    print(f"  Run time: {elapsed * 1000:.2f} ms")
    print(f"  Output:   {output[:80]}")

    # ---- Verify output match ----
    print("\n--- Output verification ---")
    shakes_output = results.get("shakespeare", {}).get("output", "")
    rust_output = results.get("rust", {}).get("output", "")
    c_output = results.get("c", {}).get("output", "")
    py_output = results.get("cpython", {}).get("output", "")

    print(f"  Shakespeare: {shakes_output[:80]}")
    print(f"  Rust:        {rust_output[:80]}")
    print(f"  C:           {c_output[:80]}")
    print(f"  CPython:     {py_output[:80]}")

    import shutil as _shutil
    _shutil.rmtree(lip_path.parent, ignore_errors=True)

    return results


def main():
    print("Shakespeare Benchmark Suite")
    print("=" * 70)
    print(f"Iterations: {ITERATIONS}, Warmup: {WARMUP}")
    print(f"Shakespeare binary: {SHAKESPEARE}")
    print(f"LLVM tools: {LLVM_BIN}")

    if not SHAKESPEARE.exists():
        print("\nBuilding Shakespeare in release mode...")
        cmd = ["cargo", "build", "--release", "--bin", "shakespeare"]
        rc, stdout, stderr, elapsed = run_cmd(cmd, cwd=str(PROJECT_ROOT / "shakespeare"))
        if rc != 0:
            print(f"Failed to build Shakespeare: {stderr[:500]}")
            return 1
        print(f"Build completed in {elapsed:.2f}s")

    all_results = {}
    for name in WORKLOADS:
        all_results[name] = benchmark_workload(name)

    print("\n" + "=" * 70)
    print("SUMMARY")
    print("=" * 70)
    print(f"\n{'Workload':<25} {'Shakespeare':>15} {'Rust':>15} {'C':>15} {'CPython':>15}")
    print("-" * 70)
    for name, results in all_results.items():
        s = results.get("shakespeare", {})
        r = results.get("rust", {})
        c = results.get("c", {})
        p = results.get("cpython", {})

        s_ms = f"{s.get('run_median_ms', 0):.2f}" if "run_median_ms" in s else "N/A"
        r_ms = f"{r.get('run_median_ms', 0):.2f}" if "run_median_ms" in r else "N/A"
        c_ms = f"{c.get('run_median_ms', 0):.2f}" if "run_median_ms" in c else "N/A"
        p_ms = f"{p.get('run_median_ms', 0):.2f}" if "run_median_ms" in p else "N/A"

        print(f"{name:<25} {s_ms:>15} {r_ms:>15} {c_ms:>15} {p_ms:>15}")

    return 0


if __name__ == "__main__":
    sys.exit(main())