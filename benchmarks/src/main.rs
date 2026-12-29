//! Lipogram benchmark suite: Shakespeare vs Python vs Rust.
//!
//! Measures compilation time and execution time separately for equivalent
//! workloads across three implementations:
//!  1. Shakespeare - native LLVM compiler for Lipogram
//!  2. Python - interpreted (python3)
//!  3. Rust - native compiled (rustc -O)
//!
//! Python is an optional external benchmark dependency only. It is NOT a
//! project build or test dependency.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_dir() -> PathBuf {
    let id = COUNTER.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let dir = std::env::temp_dir().join(format!("lipogram-bench-{pid}-{id}"));
    fs::create_dir_all(&dir).expect("failed to create temp dir");
    dir
}

/// A workload definition with source for each implementation.
struct Workload {
    name: &'static str,
    lipogram: &'static str,
    python: Option<&'static str>,
    rust: Option<&'static str>,
    expected_output: &'static str,
}

/// Measurement result for a single run.
#[derive(Debug, Clone)]
struct RunResult {
    compile_time: Option<Duration>,
    run_time: Duration,
    output: String,
    success: bool,
    error: Option<String>,
}

/// Aggregate statistics across multiple runs.
#[derive(Debug, Clone)]
struct Stats {
    median_run: Duration,
    min_run: Duration,
    max_run: Duration,
    compile_time: Option<Duration>,
}

impl Stats {
    fn from_runs(runs: &[RunResult]) -> Self {
        let mut run_times: Vec<Duration> = runs
            .iter()
            .filter(|r| r.success)
            .map(|r| r.run_time)
            .collect();
        run_times.sort();

        let n = run_times.len();
        let median = if n == 0 {
            Duration::ZERO
        } else if n % 2 == 0 {
            (run_times[n / 2 - 1] + run_times[n / 2]) / 2
        } else {
            run_times[n / 2]
        };

        let compile_time = runs.first().and_then(|r| r.compile_time);

        Stats {
            median_run: median,
            min_run: run_times.first().copied().unwrap_or(Duration::ZERO),
            max_run: run_times.last().copied().unwrap_or(Duration::ZERO),
            compile_time,
        }
    }
}

/// Format a duration as milliseconds.
fn fmt_ms(d: Duration) -> String {
    format!("{:.2} ms", d.as_secs_f64() * 1000.0)
}

/// Find the Shakespeare binary.
fn find_shakespeare() -> Option<PathBuf> {
    let candidates = [
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../shakespeare/target/release/shakespeare"),
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../shakespeare/target/debug/shakespeare"),
    ];
    for c in &candidates {
        if c.is_file() {
            return Some(c.clone());
        }
    }
    // Fall back to PATH
    if let Ok(output) = Command::new("which").arg("shakespeare").output() {
        if output.status.success() {
            let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !path.is_empty() {
                return Some(PathBuf::from(path));
            }
        }
    }
    None
}

/// Run a command and measure its execution time.
fn run_command(cmd: &mut Command) -> (Duration, bool, String, String) {
    let start = Instant::now();
    let output = cmd.output();
    let elapsed = start.elapsed();
    match output {
        Ok(out) => {
            let stdout = String::from_utf8_lossy(&out.stdout).to_string();
            let stderr = String::from_utf8_lossy(&out.stderr).to_string();
            (elapsed, out.status.success(), stdout, stderr)
        }
        Err(e) => (elapsed, false, String::new(), e.to_string()),
    }
}

/// Write source to a file in a temp dir.
fn write_source(dir: &Path, name: &str, content: &str) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, content).expect(&format!("failed to write {name}"));
    path
}

/// Benchmark Shakespeare: compile Lipogram to native, then run.
fn bench_shakespeare(
    shakespeare: &Path,
    workload: &Workload,
    dir: &Path,
    iterations: usize,
) -> Stats {
    let src_path = write_source(dir, "program.lip", workload.lipogram);
    let exe_path = dir.join("program");

    // Compile once to measure compilation time
    let (compile_time, compile_ok, _, _) = run_command(
        Command::new(shakespeare)
            .args(["build", src_path.to_str().unwrap(), "-o", exe_path.to_str().unwrap()]),
    );

    if !compile_ok {
        return Stats {
            median_run: Duration::ZERO,
            min_run: Duration::ZERO,
            max_run: Duration::ZERO,
            compile_time: None,
        };
    }

    // Run multiple times to measure execution time
    let mut runs: Vec<RunResult> = Vec::with_capacity(iterations);
    for _ in 0..iterations {
        let (run_time, ok, output, stderr) = run_command(&mut Command::new(&exe_path));
        runs.push(RunResult {
            compile_time: Some(compile_time),
            run_time,
            output: output.trim().to_string(),
            success: ok,
            error: if ok { None } else { Some(stderr.trim().to_string()) },
        });
    }

    Stats::from_runs(&runs)
}

/// Benchmark Python: run Python source directly.
fn bench_python(
    workload: &Workload,
    dir: &Path,
    iterations: usize,
) -> Option<Stats> {
    let python_src = workload.python?;
    let src_path = write_source(dir, "program.py", python_src);

    // Warmup
    let _ = Command::new("python3").arg(&src_path).output();

    // Measure
    let mut runs: Vec<RunResult> = Vec::with_capacity(iterations);
    for _ in 0..iterations {
        let start = Instant::now();
        let output = Command::new("python3").arg(&src_path).output();
        let run_time = start.elapsed();
        match output {
            Ok(out) => {
                let stdout = String::from_utf8_lossy(&out.stdout).to_string();
                runs.push(RunResult {
                    compile_time: None,
                    run_time,
                    output: stdout.trim().to_string(),
                    success: out.status.success(),
                    error: if out.status.success() {
                        None
                    } else {
                        Some(String::from_utf8_lossy(&out.stderr).trim().to_string())
                    },
                });
            }
            Err(e) => {
                runs.push(RunResult {
                    compile_time: None,
                    run_time,
                    output: String::new(),
                    success: false,
                    error: Some(e.to_string()),
                });
            }
        }
    }

    Some(Stats::from_runs(&runs))
}

/// Benchmark Rust: compile Rust source, then run.
fn bench_rust(workload: &Workload, dir: &Path, iterations: usize) -> Option<Stats> {
    let rust_src = workload.rust?;
    let src_path = write_source(dir, "program.rs", rust_src);
    let exe_path = dir.join("program");

    // Compile with optimization
    let (compile_time, compile_ok, _, _) = run_command(
        Command::new("rustc")
            .args(["-O", "-o", exe_path.to_str().unwrap(), src_path.to_str().unwrap()]),
    );

    if !compile_ok {
        return None;
    }

    // Warmup
    let _ = Command::new(&exe_path).output();

    // Measure execution
    let mut runs: Vec<RunResult> = Vec::with_capacity(iterations);
    for _ in 0..iterations {
        let (run_time, ok, output, stderr) = run_command(&mut Command::new(&exe_path));
        runs.push(RunResult {
            compile_time: Some(compile_time),
            run_time,
            output: output.trim().to_string(),
            success: ok,
            error: if ok { None } else { Some(stderr.trim().to_string()) },
        });
    }

    Some(Stats::from_runs(&runs))
}

const WORKLOADS: &[Workload] = &[
    Workload {
        name: "integer_loop",
        lipogram: "x = 0\nfor i in range(100000):\n    x = x + i\nprint(x)\n",
        python: Some("x = 0\nfor i in range(100000):\n    x = x + i\nprint(x)\n"),
        rust: Some(
            "fn main() {\n    let mut x: i64 = 0;\n    for i in 0..100000 {\n        x = x + i;\n    }\n    println!(\"{}\", x);\n}\n",
        ),
        expected_output: "4999950000",
    },
    Workload {
        name: "nested_loop",
        lipogram: "x = 0\nfor i in range(100):\n    for j in range(100):\n        x = x + i * j\nprint(x)\n",
        python: Some("x = 0\nfor i in range(100):\n    for j in range(100):\n        x = x + i * j\nprint(x)\n"),
        rust: Some(
            "fn main() {\n    let mut x: i64 = 0;\n    for i in 0..100 {\n        for j in 0..100 {\n            x = x + i * j;\n        }\n    }\n    println!(\"{}\", x);\n}\n",
        ),
        expected_output: "24502500",
    },
    Workload {
        name: "decimal_loop",
        lipogram: "x = 0.0\nfor i in range(100000):\n    x = x + 0.1\nprint(x)\n",
        python: Some("x = 0.0\nfor i in range(100000):\n    x = x + 0.1\nprint(x)\n"),
        rust: Some(
            "fn main() {\n    let mut x: f64 = 0.0;\n    for _ in 0..100000 {\n        x = x + 0.1;\n    }\n    println!(\"{}\", x);\n}\n",
        ),
        expected_output: "10000.000000018848",
    },
    Workload {
        name: "fib_recursive",
        lipogram: "func fib(n):\n    if n <= 1:\n        return n\n    return fib(n - 1) + fib(n - 2)\nprint(fib(20))\n",
        python: Some("def fib(n):\n    if n <= 1:\n        return n\n    return fib(n - 1) + fib(n - 2)\nprint(fib(20))\n"),
        rust: Some(
            "fn fib(n: i64) -> i64 {\n    if n <= 1 { return n; }\n    fib(n - 1) + fib(n - 2)\n}\nfn main() {\n    println!(\"{}\", fib(20));\n}\n",
        ),
        expected_output: "6765",
    },
    Workload {
        name: "fib_iterative",
        lipogram: "func fib(n):\n    a = 0\n    b = 1\n    for i in range(n):\n        t = a + b\n        a = b\n        b = t\n    return a\nprint(fib(30))\n",
        python: Some("def fib(n):\n    a = 0\n    b = 1\n    for i in range(n):\n        t = a + b\n        a = b\n        b = t\n    return a\nprint(fib(30))\n"),
        rust: Some(
            "fn fib(n: i64) -> i64 {\n    let mut a: i64 = 0;\n    let mut b: i64 = 1;\n    for _ in 0..n {\n        let t = a + b;\n        a = b;\n        b = t;\n    }\n    a\n}\nfn main() {\n    println!(\"{}\", fib(30));\n}\n",
        ),
        expected_output: "832040",
    },
    Workload {
        name: "function_call_overhead",
        lipogram: "func add(a, b):\n    return a + b\nx = 0\nfor i in range(100000):\n    x = x + add(i, 1)\nprint(x)\n",
        python: Some("def add(a, b):\n    return a + b\nx = 0\nfor i in range(100000):\n    x = x + add(i, 1)\nprint(x)\n"),
        rust: Some(
            "fn add(a: i64, b: i64) -> i64 {\n    a + b\n}\nfn main() {\n    let mut x: i64 = 0;\n    for i in 0..100000 {\n        x = x + add(i, 1);\n    }\n    println!(\"{}\", x);\n}\n",
        ),
        expected_output: "5000050000",
    },
    Workload {
        name: "collection_ops",
        lipogram: "nums = [1, 2, 3, 4, 5]\nnums.append(6)\nnums.append(7)\ns = 0\nfor i in range(len(nums)):\n    s = s + nums[i]\nprint(s)\n",
        python: Some("nums = [1, 2, 3, 4, 5]\nnums.append(6)\nnums.append(7)\ns = 0\nfor i in range(len(nums)):\n    s = s + nums[i]\nprint(s)\n"),
        rust: Some(
            "fn main() {\n    let mut nums: Vec<i64> = vec![1, 2, 3, 4, 5];\n    nums.push(6);\n    nums.push(7);\n    let mut s: i64 = 0;\n    for i in 0..nums.len() {\n        s = s + nums[i];\n    }\n    println!(\"{}\", s);\n}\n",
        ),
        expected_output: "28",
    },
    Workload {
        name: "string_ops",
        lipogram: "s = \"Hello\"\nt = \"World\"\nprint(s + \" \" + t)\nprint(s[0:3])\nprint(len(s))\n",
        python: Some("s = \"Hello\"\nt = \"World\"\nprint(s + \" \" + t)\nprint(s[0:3])\nprint(len(s))\n"),
        rust: Some(
            "fn main() {\n    let s = \"Hello\";\n    let t = \"World\";\n    println!(\"{} {}\", s, t);\n    println!(\"{}\", &s[0..3]);\n    println!(\"{}\", s.len());\n}\n",
        ),
        expected_output: "Hello World\nHel\n5",
    },
];

fn main() {
    let shakespeare = match find_shakespeare() {
        Some(b) => b,
        None => {
            eprintln!("error: shakespeare binary not found. Build with `cargo build --release` in shakespeare/");
            std::process::exit(1);
        }
    };

    println!("Lipogram Benchmark Suite");
    println!("========================");
    println!("Shakespeare: {}", shakespeare.display());
    println!("Python: 3.15.3");
    println!("Rust: 1.97.1");
    println!("Iterations per workload: 5");
    println!("Warmup: 1 run per implementation");
    println!();

    let iterations = 5;
    let mut all_results: HashMap<&'static str, (Stats, Option<Stats>, Option<Stats>)> =
        HashMap::new();

    for workload in WORKLOADS {
        println!("Workload: {}", workload.name);
        println!("  Expected output: {}", workload.expected_output);

        // Shakespeare
        let dir = temp_dir();
        let shakespeare_stats = bench_shakespeare(&shakespeare, workload, &dir, iterations);

        // Python
        let python_stats = bench_python(workload, &dir, iterations);

        // Rust
        let rust_stats = bench_rust(workload, &dir, iterations);

        all_results.insert(
            workload.name,
            (
                shakespeare_stats.clone(),
                python_stats.clone(),
                rust_stats.clone(),
            ),
        );

        // Cleanup
        let _ = fs::remove_dir_all(&dir);

        println!(
            "  Shakespeare: compile={} run={} median={}",
            shakespeare_stats
                .compile_time
                .map(|d| fmt_ms(d))
                .unwrap_or_else(|| "N/A".to_string()),
            fmt_ms(shakespeare_stats.median_run),
            fmt_ms(shakespeare_stats.median_run)
        );

        if let Some(ref ps) = python_stats {
            println!(
                "  Python:      run={} median={} (min={} max={})",
                fmt_ms(ps.median_run),
                fmt_ms(ps.median_run),
                fmt_ms(ps.min_run),
                fmt_ms(ps.max_run)
            );
        } else {
            println!("  Python:      N/A (no Python source)");
        }

        if let Some(ref rs) = rust_stats {
            println!(
                "  Rust:        compile={} run={} median={}",
                rs.compile_time.map(|d| fmt_ms(d)).unwrap_or_else(|| "N/A".to_string()),
                fmt_ms(rs.median_run),
                fmt_ms(rs.median_run)
            );
        } else {
            println!("  Rust:        N/A (no Rust source)");
        }

        // Speedup calculations
        if let (Some(ps), Some(rs)) = (python_stats, rust_stats) {
            if shakespeare_stats.median_run > Duration::ZERO {
                let vs_python = ps.median_run.as_secs_f64()
                    / shakespeare_stats.median_run.as_secs_f64();
                let vs_rust = rs.median_run.as_secs_f64()
                    / shakespeare_stats.median_run.as_secs_f64();
                println!(
                    "  Speedup vs Python: {:.2}x, vs Rust: {:.2}x",
                    vs_python, vs_rust
                );
            }
        }
        println!();
    }

    println!("=== Summary ===");
    println!(
        "{:<25} {:>12} {:>12} {:>12} {:>12} {:>12}",
        "Workload",
        "Shakespeare",
        "Python",
        "Rust",
        "vs Python",
        "vs Rust"
    );

    for (name, (s, p, r)) in &all_results {
        let s_str = if s.median_run > Duration::ZERO {
            fmt_ms(s.median_run)
        } else {
            "N/A".to_string()
        };
        let p_str = p.as_ref().map(|ps| fmt_ms(ps.median_run)).unwrap_or_else(|| "N/A".to_string());
        let r_str = r.as_ref().map(|rs| fmt_ms(rs.median_run)).unwrap_or_else(|| "N/A".to_string());
        let vs_python = p.as_ref().and_then(|ps| {
            if s.median_run > Duration::ZERO {
                Some(format!("{:.2}x", ps.median_run.as_secs_f64() / s.median_run.as_secs_f64()))
            } else {
                None
            }
        });
        let vs_rust = r.as_ref().and_then(|rs| {
            if s.median_run > Duration::ZERO {
                Some(format!("{:.2}x", rs.median_run.as_secs_f64() / s.median_run.as_secs_f64()))
            } else {
                None
            }
        });
        println!(
            "{:<25} {:>12} {:>12} {:>12} {:>12} {:>12}",
            name,
            s_str,
            p_str,
            r_str,
            vs_python.unwrap_or_else(|| "N/A".to_string()),
            vs_rust.unwrap_or_else(|| "N/A".to_string())
        );
    }
}
