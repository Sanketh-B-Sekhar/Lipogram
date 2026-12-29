//! Shakespeare compiler entry point.
//!
//! Usage:
//!   shakespeare build <file.lip> [--output out]
//!   shakespeare run <file.lip>
//!   shakespeare check <file.lip>
//!   shakespeare version
//!   shakespeare help

use std::process::ExitCode;

fn main() -> ExitCode {
    shakespeare::cli::run()
}
