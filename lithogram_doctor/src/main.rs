//! lithogram_doctor - health-check and verification utility for the
//! Lipogram/Shakespeare toolchain.

use std::process::ExitCode;

use clap::Parser;
use lithogram_doctor::{run_benchmarks, run_health_check, run_tests};

#[derive(Parser, Debug)]
#[command(
    name = "lithogram_doctor",
    version = "0.1.0",
    about = "Lithogram Doctor - health-check and verification utility for the Lipogram/Shakespeare toolchain",
    long_about = "Lithogram Doctor provides environment diagnostics, compiler health checks,\nand integration with the existing Rust test suite under one clean interface."
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,

    /// Disable coloured output.
    #[arg(long = "no-colour", global = true)]
    no_colour: bool,
}

#[derive(clap::Subcommand, Debug)]
enum Commands {
    /// Run a comprehensive health check (environment, compiler, tests).
    Check,

    /// Run existing test suites.
    #[command(name = "test")]
    Test {
        /// Test category to run: unit, integration, benchmarks, or all.
        #[arg(short = 'c', long = "category", default_value = "all")]
        category: String,
    },

    /// Run benchmark workloads separately from correctness tests.
    Benchmarks,
}

fn main() -> ExitCode {
    let cli = Cli::parse();

    let result = match cli.command {
        None | Some(Commands::Check) => {
            run_health_check(cli.no_colour)
        }
        Some(Commands::Test { category }) => {
            run_tests(&[category], cli.no_colour)
        }
        Some(Commands::Benchmarks) => {
            run_benchmarks(cli.no_colour)
        }
    };

    result.exit_code()
}
