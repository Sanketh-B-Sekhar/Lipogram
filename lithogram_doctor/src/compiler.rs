//! Compiler health checks for lithogram_doctor.
//!
//! Verifies that the Shakespeare toolchain can compile and execute
//! Lipogram programs end-to-end.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::output::Colour;

/// Result of a single compiler check.
#[derive(Debug, Clone, PartialEq)]
pub enum CheckStatus {
    Ok,
    Warning(String),
    Missing(String),
    Error(String),
}

/// A single compiler check result.
#[derive(Debug, Clone)]
pub struct Check {
    pub name: String,
    pub status: CheckStatus,
    pub detail: Option<String>,
}

/// All compiler check results.
#[derive(Debug, Default)]
pub struct CompilerReport {
    pub checks: Vec<Check>,
}

impl CompilerReport {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, check: Check) {
        self.checks.push(check);
    }

    pub fn all_ok(&self) -> bool {
        self.checks
            .iter()
            .all(|c| matches!(c.status, CheckStatus::Ok | CheckStatus::Warning(_)))
    }
}

/// Run all compiler health checks.
pub fn run_compiler_checks(_colour: &Colour) -> CompilerReport {
    let mut report = CompilerReport::new();

    report.push(check_shakespeare_binary());
    report.push(check_shakespeare_version());
    report.push(check_native_compilation());
    report.push(check_runtime_execution());
    report.push(check_runtime_errors());
    report.push(check_exit_codes());
    report.push(check_temp_cleanup());

    report
}

/// Check that the shakespeare compiler binary exists or can be built.
fn check_shakespeare_binary() -> Check {
    let root = match crate::environment::project_root() {
        Some(r) => r,
        None => {
            return Check {
                name: "Shakespeare compiler".to_string(),
                status: CheckStatus::Error("CARGO_MANIFEST_DIR not set".to_string()),
                detail: None,
            };
        }
    };

    let release_bin = root.join("shakespeare/target/release/shakespeare");
    if release_bin.is_file() {
        return Check {
            name: "Shakespeare compiler".to_string(),
            status: CheckStatus::Ok,
            detail: Some(format!("found at {}", release_bin.display())),
        };
    }

    match Command::new("cargo")
        .args([
            "build",
            "--release",
            "--manifest-path",
            &format!("{}/Cargo.toml", root.join("shakespeare").display()),
        ])
        .output()
    {
        Ok(out) if out.status.success() => Check {
            name: "Shakespeare compiler".to_string(),
            status: CheckStatus::Ok,
            detail: Some("built successfully with cargo build --release".to_string()),
        },
        _ => Check {
            name: "Shakespeare compiler".to_string(),
            status: CheckStatus::Error("could not build shakespeare compiler".to_string()),
            detail: None,
        },
    }
}

/// Check `shakespeare version` output.
fn check_shakespeare_version() -> Check {
    let binary = match find_shakespeare_binary() {
        Some(b) => b,
        None => {
            return Check {
                name: "Shakespeare version".to_string(),
                status: CheckStatus::Missing("shakespeare binary not available".to_string()),
                detail: None,
            };
        }
    };

    let out = Command::new(&path_as_arg(&binary)).arg("version").output();
    match out {
        Ok(out) if out.status.success() => {
            let version = String::from_utf8_lossy(&out.stdout).trim().to_string();
            Check {
                name: "Shakespeare version".to_string(),
                status: CheckStatus::Ok,
                detail: Some(version),
            }
        }
        _ => Check {
            name: "Shakespeare version".to_string(),
            status: CheckStatus::Error("`shakespeare version` failed".to_string()),
            detail: None,
        },
    }
}

/// Compile a small Lipogram program to a native executable.
fn check_native_compilation() -> Check {
    let binary = match find_shakespeare_binary() {
        Some(b) => b,
        None => {
            return Check {
                name: "Native compilation".to_string(),
                status: CheckStatus::Missing("shakespeare binary not available".to_string()),
                detail: None,
            };
        }
    };

    let tmp_dir = match temp_dir("doctor-compile") {
        Ok(d) => d,
        Err(e) => {
            return Check {
                name: "Native compilation".to_string(),
                status: CheckStatus::Error(e),
                detail: None,
            };
        }
    };

    let src_path = tmp_dir.join("program.lip");
    let exe_path = tmp_dir.join("program");

    let source = "x = 42\nprint(x)\n";

    match fs::write(&src_path, source) {
        Ok(()) => {}
        Err(e) => {
            return Check {
                name: "Native compilation".to_string(),
                status: CheckStatus::Error(format!("cannot write test source: {e}")),
                detail: None,
            };
        }
    }

    let result = Command::new(path_as_arg(&binary))
        .args([
            "build",
            src_path.to_str().unwrap(),
            "-o",
            exe_path.to_str().unwrap(),
        ])
        .output();

    match result {
        Ok(out) if out.status.success() => {
            if exe_path.is_file() {
                Check {
                    name: "Native compilation".to_string(),
                    status: CheckStatus::Ok,
                    detail: Some("compiled test program to native executable".to_string()),
                }
            } else {
                Check {
                    name: "Native compilation".to_string(),
                    status: CheckStatus::Error("compilation succeeded but no output file".to_string()),
                    detail: None,
                }
            }
        }
        _ => Check {
            name: "Native compilation".to_string(),
            status: CheckStatus::Error("`shakespeare build` failed for test program".to_string()),
            detail: None,
        },
    }
}

/// Execute a compiled Lipogram program and verify its output.
fn check_runtime_execution() -> Check {
    let binary = match find_shakespeare_binary() {
        Some(b) => b,
        None => {
            return Check {
                name: "Runtime execution".to_string(),
                status: CheckStatus::Missing("shakespeare binary not available".to_string()),
                detail: None,
            };
        }
    };

    let tmp_dir = match temp_dir("doctor-run") {
        Ok(d) => d,
        Err(e) => {
            return Check {
                name: "Runtime execution".to_string(),
                status: CheckStatus::Error(e),
                detail: None,
            };
        }
    };

    let src_path = tmp_dir.join("program.lip");
    let exe_path = tmp_dir.join("program");

    let source = "func fact(n):\n    if n <= 1:\n        return 1\n    return n * fact(n - 1)\nprint(fact(5))\n";

    match fs::write(&src_path, source) {
        Ok(()) => {}
        Err(e) => {
            return Check {
                name: "Runtime execution".to_string(),
                status: CheckStatus::Error(format!("cannot write test source: {e}")),
                detail: None,
            };
        }
    }

    let build_result = Command::new(path_as_arg(&binary))
        .args([
            "build",
            src_path.to_str().unwrap(),
            "-o",
            exe_path.to_str().unwrap(),
        ])
        .output();

    if build_result.is_err() || !build_result.unwrap().status.success() {
        return Check {
            name: "Runtime execution".to_string(),
            status: CheckStatus::Error("failed to build test program".to_string()),
            detail: None,
        };
    }

    let run_result = Command::new(&exe_path).output();

    match run_result {
        Ok(out) if out.status.success() => {
            let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if stdout == "120" {
                Check {
                    name: "Runtime execution".to_string(),
                    status: CheckStatus::Ok,
                    detail: Some(format!("factorial(5) = {stdout}")),
                }
            } else {
                Check {
                    name: "Runtime execution".to_string(),
                    status: CheckStatus::Error(format!("unexpected output: {stdout}")),
                    detail: None,
                }
            }
        }
        _ => Check {
            name: "Runtime execution".to_string(),
            status: CheckStatus::Error("compiled program failed to execute".to_string()),
            detail: None,
        },
    }
}

/// Verify that runtime errors are reported correctly.
fn check_runtime_errors() -> Check {
    let binary = match find_shakespeare_binary() {
        Some(b) => b,
        None => {
            return Check {
                name: "Runtime errors".to_string(),
                status: CheckStatus::Missing("shakespeare binary not available".to_string()),
                detail: None,
            };
        }
    };

    let tmp_dir = match temp_dir("doctor-error") {
        Ok(d) => d,
        Err(e) => {
            return Check {
                name: "Runtime errors".to_string(),
                status: CheckStatus::Error(e),
                detail: None,
            };
        }
    };

    let src_path = tmp_dir.join("program.lip");
    let exe_path = tmp_dir.join("program");

    let source = "x = 10 / 0\nprint(x)\n";

    match fs::write(&src_path, source) {
        Ok(()) => {}
        Err(e) => {
            return Check {
                name: "Runtime errors".to_string(),
                status: CheckStatus::Error(format!("cannot write test source: {e}")),
                detail: None,
            };
        }
    }

    let build_result = Command::new(path_as_arg(&binary))
        .args([
            "build",
            src_path.to_str().unwrap(),
            "-o",
            exe_path.to_str().unwrap(),
        ])
        .output();

    if build_result.is_err() || !build_result.unwrap().status.success() {
        return Check {
            name: "Runtime errors".to_string(),
            status: CheckStatus::Error("failed to build error test program".to_string()),
            detail: None,
        };
    }

    let run_result = Command::new(&exe_path).output();

    match run_result {
        Ok(out) if !out.status.success() => {
            let stderr = String::from_utf8_lossy(&out.stderr);
            if stderr.contains("division by zero") || stderr.contains("Division by zero") {
                Check {
                    name: "Runtime errors".to_string(),
                    status: CheckStatus::Ok,
                    detail: Some("division by zero correctly reported at runtime".to_string()),
                }
            } else {
                Check {
                    name: "Runtime errors".to_string(),
                    status: CheckStatus::Warning(
                        "runtime error occurred but message unexpected".to_string(),
                    ),
                    detail: Some(format!("stderr: {stderr}")),
                }
            }
        }
        _ => Check {
            name: "Runtime errors".to_string(),
            status: CheckStatus::Error(
                "division by zero did not produce a runtime error".to_string(),
            ),
            detail: None,
        },
    }
}

/// Verify that exit codes are propagated correctly.
fn check_exit_codes() -> Check {
    let binary = match find_shakespeare_binary() {
        Some(b) => b,
        None => {
            return Check {
                name: "Exit codes".to_string(),
                status: CheckStatus::Missing("shakespeare binary not available".to_string()),
                detail: None,
            };
        }
    };

    let tmp_dir = match temp_dir("doctor-exit") {
        Ok(d) => d,
        Err(e) => {
            return Check {
                name: "Exit codes".to_string(),
                status: CheckStatus::Error(e),
                detail: None,
            };
        }
    };

    let src_path = tmp_dir.join("program.lip");
    let exe_path = tmp_dir.join("program");

    let source = "print(undefined_function())\n";

    match fs::write(&src_path, source) {
        Ok(()) => {}
        Err(e) => {
            return Check {
                name: "Exit codes".to_string(),
                status: CheckStatus::Error(format!("cannot write test source: {e}")),
                detail: None,
            };
        }
    }

    let result = Command::new(path_as_arg(&binary))
        .args([
            "build",
            src_path.to_str().unwrap(),
            "-o",
            exe_path.to_str().unwrap(),
        ])
        .output();

    match result {
        Ok(out) if !out.status.success() => Check {
            name: "Exit codes".to_string(),
            status: CheckStatus::Ok,
            detail: Some(
                "compiler returns non-zero exit code on build failure".to_string(),
            ),
        },
        _ => Check {
            name: "Exit codes".to_string(),
            status: CheckStatus::Error(
                "compiler did not return non-zero exit code on build failure".to_string(),
            ),
            detail: None,
        },
    }
}

/// Verify that temporary files are cleaned up after compilation.
fn check_temp_cleanup() -> Check {
    let tmp_base = std::env::temp_dir();
    let before = list_shakespeare_temp_dirs(&tmp_base).len();

    let binary = match find_shakespeare_binary() {
        Some(b) => b,
        None => {
            return Check {
                name: "Temporary file cleanup".to_string(),
                status: CheckStatus::Warning(
                    "shakespeare binary not available; skipping cleanup check".to_string(),
                ),
                detail: None,
            };
        }
    };

    let tmp_dir = match temp_dir("doctor-cleanup") {
        Ok(d) => d,
        Err(e) => {
            return Check {
                name: "Temporary file cleanup".to_string(),
                status: CheckStatus::Error(e),
                detail: None,
            };
        }
    };

    let src_path = tmp_dir.join("program.lip");
    let exe_path = tmp_dir.join("program");

    match fs::write(&src_path, "print(1)\n") {
        Ok(()) => {}
        Err(e) => {
            return Check {
                name: "Temporary file cleanup".to_string(),
                status: CheckStatus::Error(format!("cannot write test source: {e}")),
                detail: None,
            };
        }
    }

    let _ = Command::new(path_as_arg(&binary))
        .args([
            "build",
            src_path.to_str().unwrap(),
            "-o",
            exe_path.to_str().unwrap(),
        ])
        .output();

    let _ = Command::new(&exe_path).output();

    let _ = fs::remove_dir_all(&tmp_dir);

    let after = list_shakespeare_temp_dirs(&tmp_base).len();

    if after <= before {
        Check {
            name: "Temporary file cleanup".to_string(),
            status: CheckStatus::Ok,
            detail: Some("no stray temp directories after build+run".to_string()),
        }
    } else {
        Check {
            name: "Temporary file cleanup".to_string(),
            status: CheckStatus::Warning(
                "temp directories may not be fully cleaned up".to_string(),
            ),
            detail: None,
        }
    }
}

/// Find the shakespeare compiler binary.
fn find_shakespeare_binary() -> Option<PathBuf> {
    let root = crate::environment::project_root()?;
    let candidates = [
        root.join("shakespeare/target/release/shakespeare"),
        root.join("shakespeare/target/debug/shakespeare"),
    ];
    for c in &candidates {
        if c.is_file() {
            return Some(c.clone());
        }
    }
    None
}

/// Convert a PathBuf to an OsStr-compatible argument for Command.
fn path_as_arg(path: &PathBuf) -> &Path {
    path.as_path()
}

/// Create a unique temporary directory.
fn temp_dir(prefix: &str) -> Result<PathBuf, String> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let id = COUNTER.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("{prefix}-{pid}-{nanos}-{id}"));
    fs::create_dir_all(&dir).map_err(|e| format!("cannot create temp directory: {e}"))?;
    Ok(dir)
}

/// List directories matching shakespeare temp dir patterns.
fn list_shakespeare_temp_dirs(base: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(read_dir) = fs::read_dir(base) {
        for entry in read_dir.flatten() {
            let name = entry.file_name();
            let name_str = name.to_string_lossy();
            if name_str.starts_with("shakespeare-build-")
                || name_str.starts_with("shakespeare-run-")
                || name_str.starts_with("doctor-compile-")
                || name_str.starts_with("doctor-run-")
                || name_str.starts_with("doctor-error-")
                || name_str.starts_with("doctor-exit-")
                || name_str.starts_with("doctor-cleanup-")
            {
                out.push(entry.path());
            }
        }
    }
    out
}

/// Print the compiler report to stdout.
pub fn print_compiler_report(report: &CompilerReport, colour: &Colour) {
    colour.writeln("");
    colour.writeln(&colour.bold("Compiler"));
    colour.writeln("");

    for check in &report.checks {
        let (symbol, status_color) = match &check.status {
            CheckStatus::Ok => ("✓", colour.green("OK")),
            CheckStatus::Warning(_) => ("⚠", colour.yellow("WARN")),
            CheckStatus::Missing(_) => ("✗", colour.red("MISSING")),
            CheckStatus::Error(_) => ("✗", colour.red("ERROR")),
        };

        colour.write(&format!("  {} {}\n", symbol, check.name));
        colour.write(&format!("      {}\n", status_color));

        match &check.status {
            CheckStatus::Ok => {
                if let Some(detail) = &check.detail {
                    colour.write(&format!("      {}\n", colour.muted(detail)));
                }
            }
            CheckStatus::Warning(msg) | CheckStatus::Missing(msg) | CheckStatus::Error(msg) => {
                colour.write(&format!("      {msg}\n"));
            }
        }
    }
}
