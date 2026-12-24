//! Shakespeare compiler entry point.
//!
//! Usage:
//!   shakespeare build <file.lip> [--debug|--release|--max]
//!   shakespeare run <file.lip>
//!   shakespeare check <file.lip>
//!   shakespeare version
//!   shakespeare help

use std::process::ExitCode;

fn main() -> ExitCode {
    match shakespeare::cli::run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("shakespeare: {e}");
            ExitCode::FAILURE
        }
    }
}
