//! Environment diagnostics for lithogram_doctor.
//!
//! Checks for Rust, Cargo, LLVM tools, and project configuration.
//! Never modifies the user's system.

use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::output::Colour;

/// Result of a single environment check.
#[derive(Debug, Clone, PartialEq)]
pub enum CheckStatus {
    Ok,
    Warning(String),
    Missing(String),
    Error(String),
}

/// A single environment check result.
#[derive(Debug, Clone)]
pub struct Check {
    pub name: String,
    pub status: CheckStatus,
    pub detail: Option<String>,
}

/// All environment check results.
#[derive(Debug, Default)]
pub struct EnvironmentReport {
    pub checks: Vec<Check>,
}

impl EnvironmentReport {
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

    pub fn any_missing(&self) -> bool {
        self.checks
            .iter()
            .any(|c| matches!(c.status, CheckStatus::Missing(_)))
    }
}

/// Run all environment diagnostics.
pub fn run_environment_checks(_colour: &Colour) -> EnvironmentReport {
    let mut report = EnvironmentReport::new();

    report.push(check_rust());
    report.push(check_cargo());
    report.push(check_rustc());
    report.push(check_llvm_tool("llvm-config"));
    report.push(check_llvm_tool("opt"));
    report.push(check_llvm_tool("llc"));
    report.push(check_llvm_tool("clang"));
    report.push(check_project_files());
    report.push(check_shakespeare_build());

    report
}

/// Check that the `rustc` compiler is available.
fn check_rust() -> Check {
    match Command::new("rustc").arg("--version").output() {
        Ok(out) if out.status.success() => {
            let version = String::from_utf8_lossy(&out.stdout).trim().to_string();
            Check {
                name: "Rust installation".to_string(),
                status: CheckStatus::Ok,
                detail: Some(version),
            }
        }
        _ => Check {
            name: "Rust installation".to_string(),
            status: CheckStatus::Missing("rustc not found in PATH".to_string()),
            detail: None,
        },
    }
}

/// Check that `cargo` is available.
fn check_cargo() -> Check {
    match Command::new("cargo").arg("--version").output() {
        Ok(out) if out.status.success() => {
            let version = String::from_utf8_lossy(&out.stdout).trim().to_string();
            Check {
                name: "Cargo".to_string(),
                status: CheckStatus::Ok,
                detail: Some(version),
            }
        }
        _ => Check {
            name: "Cargo".to_string(),
            status: CheckStatus::Missing("cargo not found in PATH".to_string()),
            detail: None,
        },
    }
}

/// Check that `rustc` is available.
fn check_rustc() -> Check {
    match Command::new("rustc").arg("--version").output() {
        Ok(out) if out.status.success() => {
            let version = String::from_utf8_lossy(&out.stdout).trim().to_string();
            Check {
                name: "rustc compiler".to_string(),
                status: CheckStatus::Ok,
                detail: Some(version),
            }
        }
        _ => Check {
            name: "rustc compiler".to_string(),
            status: CheckStatus::Missing("rustc not found".to_string()),
            detail: None,
        },
    }
}

/// Check for a specific LLVM tool using the same discovery strategy as
/// `shakespeare::cli::find_tool`.
fn check_llvm_tool(tool: &str) -> Check {
    let tool_name = format!("LLVM tool: {tool}");

    // 1. Explicit override via environment variable.
    if let Ok(dir) = env::var("SHAKESPEARE_LLVM_BIN") {
        let candidate = PathBuf::from(dir).join(tool);
        if is_executable(&candidate) {
            return Check {
                name: tool_name,
                status: CheckStatus::Ok,
                detail: Some(format!("via SHAKESPEARE_LLVM_BIN: {}", candidate.display())),
            };
        }
    }

    // 2. Search PATH.
    if let Some(paths) = env::var_os("PATH") {
        for dir in env::split_paths(&paths) {
            let candidate = dir.join(tool);
            if is_executable(&candidate) {
                return Check {
                    name: tool_name.clone(),
                    status: CheckStatus::Ok,
                    detail: Some(format!("via PATH: {}", candidate.display())),
                };
            }
        }
    }

    // 3. Ask llvm-config for its bindir (only when checking non-config tools).
    if tool != "llvm-config" {
        for cfg in [
            "llvm-config",
            "llvm-config-21",
            "llvm-config-20",
            "llvm-config-19",
            "llvm-config-18",
            "llvm-config-17",
            "llvm-config-16",
            "llvm-config-15",
            "llvm-config-14",
        ] {
            if let Ok(out) = Command::new(cfg).arg("--bindir").output() {
                if out.status.success() {
                    let dir = String::from_utf8_lossy(&out.stdout).trim().to_string();
                    if !dir.is_empty() {
                        let candidate = PathBuf::from(dir).join(tool);
                        if is_executable(&candidate) {
                            return Check {
                                name: tool_name.clone(),
                                status: CheckStatus::Ok,
                                detail: Some(format!("via {cfg}: {}", candidate.display())),
                            };
                        }
                    }
                }
            }
        }
    }

    // 4. Common install locations.
    let mut dirs: Vec<PathBuf> = vec![
        PathBuf::from("/opt/homebrew/opt/llvm/bin"),
        PathBuf::from("/opt/homebrew/opt/llvm@21/bin"),
        PathBuf::from("/opt/homebrew/opt/llvm@20/bin"),
        PathBuf::from("/opt/homebrew/opt/llvm@19/bin"),
        PathBuf::from("/opt/homebrew/opt/llvm@18/bin"),
        PathBuf::from("/usr/local/opt/llvm/bin"),
        PathBuf::from("/usr/local/opt/llvm@21/bin"),
        PathBuf::from("/usr/local/opt/llvm@20/bin"),
        PathBuf::from("/usr/local/opt/llvm@19/bin"),
        PathBuf::from("/usr/local/opt/llvm@18/bin"),
        PathBuf::from("/opt/llvm/bin"),
    ];
    for version in [21, 20, 19, 18, 17, 16, 15, 14] {
        dirs.push(PathBuf::from(format!("/usr/lib/llvm-{version}/bin")));
    }
    dirs.push(PathBuf::from("/usr/bin"));
    dirs.push(PathBuf::from("/Library/Developer/CommandLineTools/usr/bin"));

    for dir in dirs {
        let candidate = dir.join(tool);
        if is_executable(&candidate) {
            return Check {
                name: tool_name,
                status: CheckStatus::Ok,
                detail: Some(format!("at {}", candidate.display())),
            };
        }
    }

    // Distinguish required vs optional tools.
    let required = matches!(tool, "llc" | "clang");
    if required {
        Check {
            name: tool_name,
            status: CheckStatus::Missing(format!("{tool} not found; required for native compilation")),
            detail: None,
        }
    } else {
        Check {
            name: tool_name,
            status: CheckStatus::Warning(format!("{tool} not found; optional optimisation step will be skipped")),
            detail: None,
        }
    }
}

/// Return the project root directory (parent of lithogram_doctor's manifest dir).
///
/// Falls back to searching upward from the current directory for a
/// `shakespeare/` subdirectory when `CARGO_MANIFEST_DIR` is not set
/// (e.g. when running the installed binary directly).
pub fn project_root() -> Option<PathBuf> {
    // First try CARGO_MANIFEST_DIR (set when built with cargo).
    if let Ok(manifest_dir) = env::var("CARGO_MANIFEST_DIR") {
        let root = PathBuf::from(manifest_dir).parent()?.to_path_buf();
        if root.join("shakespeare").is_dir() {
            return Some(root);
        }
    }

    // Fallback: walk up from current directory looking for shakespeare/.
    if let Ok(cwd) = env::current_dir() {
        let mut dir = cwd;
        for _ in 0..10 {
            if dir.join("shakespeare").is_dir() {
                return Some(dir.clone());
            }
            if !dir.pop() {
                break;
            }
        }
    }

    None
}

/// Check that essential project files exist.
fn check_project_files() -> Check {
    let root = match project_root() {
        Some(r) => r,
        None => {
            return Check {
                name: "Project files".to_string(),
                status: CheckStatus::Error("CARGO_MANIFEST_DIR not set".to_string()),
                detail: None,
            };
        }
    };

    let shakespeare_dir = root.join("shakespeare");
    let missing: Vec<&str> = [
        "Cargo.toml",
        "build.rs",
        "src/main.rs",
        "src/lib.rs",
        "src/cli.rs",
        "src/codegen.rs",
        "src/runtime.rs",
    ]
    .iter()
    .filter(|f| !shakespeare_dir.join(f).is_file())
    .copied()
    .collect();

    if missing.is_empty() {
        Check {
            name: "Project files".to_string(),
            status: CheckStatus::Ok,
            detail: Some(format!("shakespeare crate at {}", shakespeare_dir.display())),
        }
    } else {
        Check {
            name: "Project files".to_string(),
            status: CheckStatus::Error(format!("missing files: {}", missing.join(", "))),
            detail: None,
        }
    }
}

/// Check that the shakespeare compiler can build (dry check via `cargo check`).
fn check_shakespeare_build() -> Check {
    let root = match project_root() {
        Some(r) => r,
        None => {
            return Check {
                name: "Shakespeare build".to_string(),
                status: CheckStatus::Error("CARGO_MANIFEST_DIR not set".to_string()),
                detail: None,
            };
        }
    };

    let shakespeare_dir = root.join("shakespeare");
    if !shakespeare_dir.is_dir() {
        return Check {
            name: "Shakespeare build".to_string(),
            status: CheckStatus::Error("shakespeare directory not found".to_string()),
            detail: None,
        };
    }

    match Command::new("cargo")
        .args([
            "check",
            "--manifest-path",
            &format!("{}/Cargo.toml", shakespeare_dir.display()),
        ])
        .output()
    {
        Ok(out) if out.status.success() => Check {
            name: "Shakespeare build".to_string(),
            status: CheckStatus::Ok,
            detail: Some("cargo check passes".to_string()),
        },
        _ => Check {
            name: "Shakespeare build".to_string(),
            status: CheckStatus::Error("cargo check failed for shakespeare crate".to_string()),
            detail: None,
        },
    }
}

/// Check if a path is an executable file.
fn is_executable(path: &Path) -> bool {
    path.is_file()
}

/// Print the environment report to stdout.
pub fn print_environment_report(report: &EnvironmentReport, colour: &Colour) {
    colour.writeln("");
    colour.writeln(&colour.bold("Environment"));
    colour.writeln("");

    for check in &report.checks {
        let (symbol, _status_text, status_color) = match &check.status {
            CheckStatus::Ok => ("✓", "OK", colour.green("OK")),
            CheckStatus::Warning(_msg) => ("⚠", "WARNING", colour.yellow("WARN")),
            CheckStatus::Missing(_msg) => ("✗", "MISSING", colour.red("MISSING")),
            CheckStatus::Error(_msg) => ("✗", "ERROR", colour.red("ERROR")),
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
