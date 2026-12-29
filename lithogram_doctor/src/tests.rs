//! Test integration for lithogram_doctor.
//!
//! Executes the existing Rust test suites via `cargo test` rather than
//! reimplementing them. Categories map to the existing test files.

use std::process::Command;

use crate::output::Colour;

/// Result of running a test category.
#[derive(Debug, Clone, PartialEq)]
pub enum CategoryResult {
    Passed,
    Failed,
    Skipped(String),
}

/// A test category with its result.
#[derive(Debug, Clone)]
pub struct TestCategory {
    pub name: String,
    pub result: CategoryResult,
    pub detail: Option<String>,
}

/// All test category results.
#[derive(Debug, Default)]
pub struct TestReport {
    pub categories: Vec<TestCategory>,
}

impl TestReport {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, category: TestCategory) {
        self.categories.push(category);
    }

    pub fn all_passed(&self) -> bool {
        self.categories
            .iter()
            .all(|c| matches!(c.result, CategoryResult::Passed | CategoryResult::Skipped(_)))
    }
}

/// Available test categories, mapped to existing test files/targets.
pub const TEST_CATEGORIES: &[(&str, &str, &str)] = &[
    (
        "unit",
        "lib",
        "Unit tests in shakespeare/src/lib.rs (lexer, parser, semantic, codegen)",
    ),
    (
        "integration",
        "integration_tests",
        "Integration tests in shakespeare/tests/integration_tests.rs (native compile+run)",
    ),
    (
        "benchmarks",
        "benchmarks",
        "Benchmark tests in shakespeare/tests/benchmarks.rs (performance)",
    ),
    (
        "all",
        "",
        "All test suites (unit + integration + benchmarks)",
    ),
];

/// Run all test categories.
pub fn run_all_tests(_colour: &Colour) -> TestReport {
    let mut report = TestReport::new();

    let root = match crate::environment::project_root() {
        Some(r) => r,
        None => {
            report.push(TestCategory {
                name: "all".to_string(),
                result: CategoryResult::Skipped("CARGO_MANIFEST_DIR not set".to_string()),
                detail: None,
            });
            return report;
        }
    };

    let shakespeare_dir = root.join("shakespeare");

    let shakespeare_dir_str = shakespeare_dir.to_string_lossy().to_string();

    report.push(run_cargo_test(&shakespeare_dir_str, "unit", &["--lib"]));
    report.push(run_cargo_test(
        &shakespeare_dir_str,
        "integration",
        &["--test", "integration_tests"],
    ));
    report.push(run_cargo_test(
        &shakespeare_dir_str,
        "benchmarks",
        &["--test", "benchmarks"],
    ));

    report
}

/// Run a specific test category.
pub fn run_test_category(_colour: &Colour, category: &str) -> TestReport {
    let mut report = TestReport::new();

    let root = match crate::environment::project_root() {
        Some(r) => r,
        None => {
            report.push(TestCategory {
                name: category.to_string(),
                result: CategoryResult::Skipped("CARGO_MANIFEST_DIR not set".to_string()),
                detail: None,
            });
            return report;
        }
    };

    let shakespeare_dir = root.join("shakespeare");
    let shakespeare_dir_str = shakespeare_dir.to_string_lossy().to_string();

    match category {
        "unit" => {
            report.push(run_cargo_test(&shakespeare_dir_str, "unit", &["--lib"]));
        }
        "integration" => {
            report.push(run_cargo_test(
                &shakespeare_dir_str,
                "integration",
                &["--test", "integration_tests"],
            ));
        }
        "benchmarks" => {
            report.push(run_cargo_test(
                &shakespeare_dir_str,
                "benchmarks",
                &["--test", "benchmarks"],
            ));
        }
        "all" => {
            return run_all_tests(_colour);
        }
        _ => {
            report.push(TestCategory {
                name: category.to_string(),
                result: CategoryResult::Skipped("unknown category".to_string()),
                detail: None,
            });
        }
    }

    report
}

/// Run benchmarks only (separate from correctness tests).
pub fn run_benchmarks(_colour: &Colour) -> TestReport {
    let mut report = TestReport::new();

    let root = match crate::environment::project_root() {
        Some(r) => r,
        None => {
            report.push(TestCategory {
                name: "benchmarks".to_string(),
                result: CategoryResult::Skipped("CARGO_MANIFEST_DIR not set".to_string()),
                detail: None,
            });
            return report;
        }
    };

    let shakespeare_dir = root.join("shakespeare");
    let shakespeare_dir_str = shakespeare_dir.to_string_lossy().to_string();

    report.push(run_cargo_test(
        &shakespeare_dir_str,
        "benchmarks",
        &["--test", "benchmarks", "--", "--nocapture"],
    ));

    report
}

/// Execute `cargo test` for a specific target and report the result.
fn run_cargo_test(shakespeare_dir: &str, category: &str, args: &[&str]) -> TestCategory {
    let status = Command::new("cargo")
        .args([
            "test",
            "--manifest-path",
            &format!("{shakespeare_dir}/Cargo.toml"),
        ])
        .args(args)
        .status();

    match status {
        Ok(s) if s.success() => TestCategory {
            name: category.to_string(),
            result: CategoryResult::Passed,
            detail: Some(format!("cargo test {} succeeded", args.join(" "))),
        },
        Ok(s) => TestCategory {
            name: category.to_string(),
            result: CategoryResult::Failed,
            detail: Some(format!(
                "cargo test {} failed with exit code {:?}",
                args.join(" "),
                s.code()
            )),
        },
        Err(e) => TestCategory {
            name: category.to_string(),
            result: CategoryResult::Failed,
            detail: Some(format!("could not run cargo test: {e}")),
        },
    }
}

/// Print the test report to stdout.
pub fn print_test_report(report: &TestReport, colour: &Colour) {
    colour.writeln("");
    colour.writeln(&colour.bold("Tests"));
    colour.writeln("");

    for category in &report.categories {
        let (symbol, status_color) = match &category.result {
            CategoryResult::Passed => ("✓", colour.green("PASS")),
            CategoryResult::Failed => ("✗", colour.red("FAIL")),
            CategoryResult::Skipped(_) => ("-", colour.yellow("SKIP")),
        };

        colour.write(&format!("  {} {}\n", symbol, category.name));
        colour.write(&format!("      {}\n", status_color));

        match &category.result {
            CategoryResult::Passed => {
                if let Some(detail) = &category.detail {
                    colour.write(&format!("      {}\n", colour.muted(detail)));
                }
            }
            CategoryResult::Failed | CategoryResult::Skipped(_) => {
                if let Some(detail) = &category.detail {
                    colour.write(&format!("      {detail}\n"));
                }
            }
        }
    }
}

/// Print benchmark results to stdout.
pub fn print_benchmark_report(report: &TestReport, colour: &Colour) {
    colour.writeln("");
    colour.writeln(&colour.bold("Benchmarks"));
    colour.writeln("");

    for category in &report.categories {
        let (symbol, status_color) = match &category.result {
            CategoryResult::Passed => ("✓", colour.green("PASS")),
            CategoryResult::Failed => ("✗", colour.red("FAIL")),
            CategoryResult::Skipped(_) => ("-", colour.yellow("SKIP")),
        };

        colour.write(&format!("  {} {}\n", symbol, category.name));
        colour.write(&format!("      {}\n", status_color));

        if let Some(detail) = &category.detail {
            colour.write(&format!("      {detail}\n"));
        }
    }
}
