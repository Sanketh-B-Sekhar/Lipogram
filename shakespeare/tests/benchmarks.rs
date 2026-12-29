//! Performance benchmarks for Shakespeare compiler.
//!
//! These benchmarks measure compilation time and execution time for various
//! Lipogram workloads. They replace the Python benchmark scripts
//! (benchmark.py and benchmark_full.py).
//!
//! Run with: cargo test --test benchmarks -- --nocapture

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_dir() -> PathBuf {
    let id = COUNTER.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let dir = std::env::temp_dir().join(format!("shakespeare-bench-{pid}-{id}"));
    fs::create_dir_all(&dir).expect("failed to create temp dir");
    dir
}

fn compile_and_run(
    src: &str,
    dir: &std::path::Path,
) -> (std::time::Duration, std::time::Duration, String) {
    let src_path = dir.join("program.lip");
    let exe_path = dir.join("program");

    fs::write(&src_path, src).expect("failed to write source");

    let compile_start = Instant::now();
    shakespeare::cli::build_file(
        src_path.to_string_lossy().as_ref(),
        exe_path.to_string_lossy().as_ref(),
    )
    .expect("compilation failed");
    let compile_time = compile_start.elapsed();

    let run_start = Instant::now();
    let output = Command::new(&exe_path).output().expect("failed to execute");
    let run_time = run_start.elapsed();

    assert!(
        output.status.success(),
        "program failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    (compile_time, run_time, stdout)
}

fn bench_workload(name: &str, source: &str, expected_output: &str) {
    let dir = temp_dir();
    let (compile_time, run_time, output) = compile_and_run(source, &dir);

    assert_eq!(
        output, expected_output,
        "workload '{name}' produced unexpected output"
    );

    println!(
        "  {:>25}: compile={:>6.2}ms run={:>6.2}ms output={}",
        name,
        compile_time.as_secs_f64() * 1000.0,
        run_time.as_secs_f64() * 1000.0,
        output
    );
}

#[test]
fn bench_integer_loop() {
    bench_workload(
        "integer_loop",
        "x = 0\nfor i in range(100000):\n    x = x + i\nprint(x)\n",
        "4999950000",
    );
}

#[test]
fn bench_nested_loop() {
    bench_workload(
        "nested_loop",
        "x = 0\nfor i in range(100):\n    for j in range(100):\n        x = x + i * j\nprint(x)\n",
        "24502500",
    );
}

#[test]
fn bench_decimal_loop() {
    bench_workload(
        "decimal_loop",
        "x = 0.0\nfor i in range(100000):\n    x = x + 0.1\nprint(x)\n",
        "10000.000000018848",
    );
}

#[test]
fn bench_fib_recursive() {
    bench_workload(
        "fib_recursive",
        "func fib(n):\n    if n <= 1:\n        return n\n    return fib(n - 1) + fib(n - 2)\nprint(fib(20))\n",
        "6765",
    );
}

#[test]
fn bench_fib_iterative() {
    bench_workload(
        "fib_iterative",
        "func fib(n):\n    a = 0\n    b = 1\n    for i in range(n):\n        t = a + b\n        a = b\n        b = t\n    return a\nprint(fib(30))\n",
        "832040",
    );
}

#[test]
fn bench_function_call_overhead() {
    bench_workload(
        "function_call_overhead",
        "func add(a, b):\n    return a + b\nx = 0\nfor i in range(100000):\n    x = x + add(i, 1)\nprint(x)\n",
        "5000050000",
    );
}
