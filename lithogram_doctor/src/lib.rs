//! Lithogram Doctor - health-check and verification utility for the
//! Lipogram/Shakespeare toolchain.
//!
//! Provides environment diagnostics, compiler health checks, and integration
//! with the existing Rust test suite, all under one clean CLI.

pub mod compiler;
pub mod environment;
pub mod output;
pub mod tests;

use crate::output::Colour;
use std::process::ExitCode;

/// Overall result of a doctor run.
#[derive(Debug, Clone, PartialEq)]
pub enum DoctorResult {
    AllOk,
    Warnings,
    Failures,
}

impl DoctorResult {
    pub fn exit_code(&self) -> ExitCode {
        match self {
            DoctorResult::AllOk => ExitCode::SUCCESS,
            DoctorResult::Warnings => ExitCode::SUCCESS,
            DoctorResult::Failures => ExitCode::FAILURE,
        }
    }
}

/// Run a comprehensive health check.
pub fn run_health_check(no_colour: bool) -> DoctorResult {
    let colour = Colour::new(!no_colour);

    colour.writeln(&colour.bold("LITHOGRAM DOCTOR"));
    colour.writeln("");

    // Environment diagnostics.
    let env_report = environment::run_environment_checks(&colour);
    environment::print_environment_report(&env_report, &colour);

    // Compiler health checks.
    let compiler_report = compiler::run_compiler_checks(&colour);
    compiler::print_compiler_report(&compiler_report, &colour);

    // Test integration (correctness tests, not benchmarks).
    let test_report = tests::run_all_tests(&colour);
    tests::print_test_report(&test_report, &colour);

    // Summary.
    colour.writeln("");
    colour.writeln(&colour.bold("Final result:"));

    let env_ok = env_report.all_ok();
    let compiler_ok = compiler_report.all_ok();
    let tests_ok = test_report.all_passed();

    if env_ok && compiler_ok && tests_ok {
        colour.writeln(&colour.green("  All checks passed."));
        DoctorResult::AllOk
    } else if !env_ok || !compiler_ok || !tests_ok {
        let mut failures = Vec::new();
        if !env_ok {
            failures.push("environment");
        }
        if !compiler_ok {
            failures.push("compiler");
        }
        if !tests_ok {
            failures.push("tests");
        }
        colour.writeln(&colour.red(&format!(
            "  Checks failed: {}",
            failures.join(", ")
        )));
        DoctorResult::Failures
    } else {
        colour.writeln(&colour.yellow("  Checks passed with warnings."));
        DoctorResult::Warnings
    }
}

/// Run tests for specific categories.
pub fn run_tests(categories: &[String], no_colour: bool) -> DoctorResult {
    let colour = Colour::new(!no_colour);

    colour.writeln(&colour.bold("LITHOGRAM DOCTOR — Tests"));
    colour.writeln("");

    let mut all_passed = true;

    for category in categories {
        let report = tests::run_test_category(&colour, category);
        tests::print_test_report(&report, &colour);

        for cat in &report.categories {
            if matches!(cat.result, tests::CategoryResult::Failed) {
                all_passed = false;
            }
        }
    }

    if all_passed {
        colour.writeln("");
        colour.writeln(&colour.green("  All test categories passed."));
        DoctorResult::AllOk
    } else {
        colour.writeln("");
        colour.writeln(&colour.red("  One or more test categories failed."));
        DoctorResult::Failures
    }
}

/// Run benchmarks only.
pub fn run_benchmarks(no_colour: bool) -> DoctorResult {
    let colour = Colour::new(!no_colour);

    colour.writeln(&colour.bold("LITHOGRAM DOCTOR — Benchmarks"));
    colour.writeln("");

    let report = tests::run_benchmarks(&colour);
    tests::print_benchmark_report(&report, &colour);

    let all_passed = report.all_passed();

    if all_passed {
        colour.writeln("");
        colour.writeln(&colour.green("  All benchmarks completed."));
        DoctorResult::AllOk
    } else {
        colour.writeln("");
        colour.writeln(&colour.red("  One or more benchmarks failed."));
        DoctorResult::Failures
    }
}
