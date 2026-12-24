//! Command-line interface for Shakespeare.
//!
//! Usage:
//!   shakespeare build <file.lip> [--output out]
//!   shakespeare run <file.lip>
//!   shakespeare check <file.lip>
//!   shakespeare version

use clap::Parser;
use std::env;
use std::fs;
use std::path::Path;
use std::process::Command;

use crate::lexer::Lexer;
use crate::parser::Parser as LipogramParser;
use crate::semantic::analyze;
use crate::VERSION;

#[derive(Parser)]
#[command(name = "shakespeare", version = VERSION, about = "Shakespeare - native Lipogram compiler")]
enum Cli {
    /// Compile a Lipogram source file to a native executable.
    Build {
        #[arg(value_name = "FILE")]
        input: String,
        #[arg(short = 'o', long = "output", default_value = "out")]
        output: String,
    },
    /// Build and execute a Lipogram source file.
    Run {
        #[arg(value_name = "FILE")]
        input: String,
    },
    /// Validate source code without producing an executable.
    Check {
        #[arg(value_name = "FILE")]
        input: String,
    },
    /// Display compiler information.
    Version,
}

pub fn run() -> Result<(), String> {
    let cli = Parser::parse();
    match cli {
        Cli::Build { input, output } => build(&input, &output),
        Cli::Run { input } => {
            let tmp = format!("{input}.out");
            build(&input, &tmp)?;
            let status = Command::new(&tmp)
                .status()
                .map_err(|e| format!("run failed: {e}"))?;
            if !status.success() {
                return Err(format!("program exited with {:?}", status.code()));
            }
            Ok(())
        }
        Cli::Check { input } => check(&input),
        Cli::Version => {
            println!("shakespeare {VERSION}");
            println!("LLVM backend for native Lipogram compilation");
            Ok(())
        }
    }
}

/// Parse + semantically analyze source into a Program.
fn parse_source(src: &str) -> Result<crate::ast::Program, String> {
    let mut lexer = Lexer::new(src);
    let tokens = lexer.tokenize().map_err(|d| d.to_string())?;
    let parser = LipogramParser::new(tokens);
    let program = parser.parse().map_err(|d| d.to_string())?;
    analyze(&program).map_err(|errs| {
        errs.into_iter()
            .next()
            .map(|d| d.to_string())
            .unwrap_or_else(|| "unknown error".to_string())
    })?;
    Ok(program)
}

fn build(input: &str, output: &str) -> Result<(), String> {
    let src = fs::read_to_string(input).map_err(|e| format!("cannot read {input}: {e}"))?;
    let program = parse_source(&src)?;

    // Generate LLVM IR text.
    let codegen = crate::codegen::Codegen::new("main");
    let ir = codegen.finish(&program).map_err(|d| d.to_string())?;

    let tmp = env::temp_dir();
    let ll_path = tmp.join("shakespeare_main.ll");
    let o_path = tmp.join("shakespeare_main.o");
    let rt_a_path = tmp.join("liblipogram_rt.a");
    fs::write(&ll_path, &ir).map_err(|e| format!("write ll failed: {e}"))?;
    fs::write("/tmp/shakespeare_main.ll", &ir).map_err(|e| format!("write ll failed: {e}"))?;

    // Build the runtime static library.
    let runtime_src = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src")
        .join("runtime.rs");
    let path_val = llvm_bin_dir();
    let rt_build = Command::new("rustc")
        .arg(&runtime_src)
        .arg("--crate-type=staticlib")
        .arg("-o")
        .arg(&rt_a_path)
        .env("PATH", path_val.clone())
        .output()
        .map_err(|e| format!("rustc not found: {e} (PATH={path_val})"))?;
    if !rt_build.status.success() {
        return Err(format!(
            "runtime build failed: {}",
            String::from_utf8_lossy(&rt_build.stderr)
        ));
    }

    // Assemble LLVM IR to object file.
    // First run LLVM optimizations.
    let opt_path = tmp.join("shakespeare_main.opt.ll");
    let opt = Command::new("opt")
        .arg(&ll_path)
        .arg("-O2")
        .arg("-o")
        .arg(&opt_path)
        .env("PATH", llvm_bin_dir())
        .output()
        .map_err(|e| format!("opt not found: {e}"))?;
    if !opt.status.success() {
        // Fall back to unoptimized IR if opt fails
        fs::copy(&ll_path, &opt_path).map_err(|e| format!("copy ll failed: {e}"))?;
    }

    let llc = Command::new("llc")
        .arg(&opt_path)
        .arg("-filetype=obj")
        .arg("-o")
        .arg(&o_path)
        .env("PATH", llvm_bin_dir())
        .output()
        .map_err(|e| format!("llc not found: {e}"))?;
    if !llc.status.success() {
        return Err(format!(
            "llc failed: {}",
            String::from_utf8_lossy(&llc.stderr)
        ));
    }

    // Link executable.
    let link = Command::new("clang")
        .arg(&o_path)
        .arg(&rt_a_path)
        .arg("-o")
        .arg(output)
        .env("PATH", llvm_bin_dir())
        .output()
        .map_err(|e| format!("clang not found: {e}"))?;
    if !link.status.success() {
        return Err(format!(
            "link failed: {}",
            String::from_utf8_lossy(&link.stderr)
        ));
    }

    println!("built {input} -> {output}");
    Ok(())
}

/// Locate the LLVM 20 toolchain bin directory (llc, clang, opt).
/// Returns a PATH string that includes both the LLVM toolchain directory
/// and the existing PATH (so rustc/cargo remain discoverable).
fn llvm_bin_dir() -> String {
    let existing_path = env::var("PATH").unwrap_or_default();
    let candidates = [
        "/opt/homebrew/opt/llvm@20/bin",
        "/usr/local/opt/llvm@20/bin",
        "/usr/bin",
    ];
    let mut llvm_dir = None;
    for c in &candidates {
        if Path::new(c).join("llc").exists() {
            llvm_dir = Some(c.to_string());
            break;
        }
    }
    let llvm_dir = llvm_dir.unwrap_or_else(|| "/opt/homebrew/opt/llvm@20/bin".to_string());
    if existing_path.is_empty() {
        llvm_dir
    } else {
        format!("{llvm_dir}:{existing_path}")
    }
}

fn check(input: &str) -> Result<(), String> {
    let src = fs::read_to_string(input).map_err(|e| format!("cannot read {input}: {e}"))?;
    parse_source(&src)?;
    println!("{input}: OK");
    Ok(())
}
