//! Command-line interface for Shakespeare.
//!
//! Usage:
//!   shakespeare build <file.lip> [--output out]
//!   shakespeare run <file.lip>
//!   shakespeare check <file.lip>
//!   shakespeare version
//!   shakespeare help

use clap::Parser;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::lexer::Lexer;
use crate::modules::ModuleResolver;
use crate::parser::Parser as LipogramParser;
use crate::semantic::analyze;
use crate::VERSION;

/// The runtime static library is compiled once by `build.rs` and embedded in
/// the compiler binary, so compiling a Lipogram program never requires rustc.
const RUNTIME_LIBRARY: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/liblipogram_rt.a"));

#[derive(Parser)]
#[command(
    name = "shakespeare",
    version = VERSION,
    about = "Shakespeare - native Lipogram compiler"
)]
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

pub fn run() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli {
        Cli::Build { input, output } => match build_file(&input, &output) {
            Ok(()) => {
                println!("built {input} -> {output}");
                Ok(ExitCode::SUCCESS)
            }
            Err(e) => Err(e),
        },
        Cli::Run { input } => run_file(&input),
        Cli::Check { input } => check(&input).map(|()| ExitCode::SUCCESS),
        Cli::Version => {
            println!("shakespeare {VERSION}");
            println!("LLVM backend for native Lipogram compilation");
            Ok(ExitCode::SUCCESS)
        }
    };
    match result {
        Ok(code) => code,
        Err(e) => {
            eprintln!("shakespeare: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Parse, resolve imports, and semantically analyse a source file.
fn load_and_analyze(input: &str) -> Result<(crate::ast::Program, PathBuf), String> {
    let src = fs::read_to_string(input).map_err(|e| format!("cannot read {input}: {e}"))?;
    let tokens = Lexer::new(&src)
        .tokenize()
        .map_err(|d| format!("{input}: {d}"))?;
    let program = LipogramParser::new(tokens)
        .parse()
        .map_err(|d| format!("{input}: {d}"))?;
    let base_dir = Path::new(input)
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf();
    let program =
        ModuleResolver::resolve_entry(program, &base_dir).map_err(|d| format!("{input}: {d}"))?;
    analyze(&program).map_err(|errs| {
        errs.into_iter()
            .next()
            .map(|d| format!("{input}: {d}"))
            .unwrap_or_else(|| format!("{input}: unknown error"))
    })?;
    Ok((program, base_dir))
}

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(prefix: &str) -> Result<Self, String> {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = env::temp_dir().join(format!("{prefix}-{}-{nanos}-{id}", std::process::id()));
        fs::create_dir_all(&path)
            .map_err(|e| format!("cannot create temporary directory {}: {e}", path.display()))?;
        Ok(Self { path })
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn is_executable(path: &Path) -> bool {
    path.is_file()
}

/// Locate a toolchain binary using an explicit override, PATH, `llvm-config`,
/// and common install locations. Returns `None` if the tool is unavailable.
fn find_tool(tool: &str) -> Option<PathBuf> {
    if let Ok(dir) = env::var("SHAKESPEARE_LLVM_BIN") {
        let candidate = PathBuf::from(dir).join(tool);
        if is_executable(&candidate) {
            return Some(candidate);
        }
    }

    if let Some(paths) = env::var_os("PATH") {
        for dir in env::split_paths(&paths) {
            let candidate = dir.join(tool);
            if is_executable(&candidate) {
                return Some(candidate);
            }
        }
    }

    // Ask llvm-config for its bindir when it is available.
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
                        return Some(candidate);
                    }
                }
            }
        }
    }

    let mut dirs: Vec<PathBuf> = vec![
        PathBuf::from("/opt/homebrew/opt/llvm@21/bin"),
        PathBuf::from("/opt/homebrew/opt/llvm@20/bin"),
        PathBuf::from("/opt/homebrew/opt/llvm@19/bin"),
        PathBuf::from("/opt/homebrew/opt/llvm@18/bin"),
        PathBuf::from("/opt/homebrew/opt/llvm/bin"),
        PathBuf::from("/usr/local/opt/llvm@21/bin"),
        PathBuf::from("/usr/local/opt/llvm@20/bin"),
        PathBuf::from("/usr/local/opt/llvm@19/bin"),
        PathBuf::from("/usr/local/opt/llvm@18/bin"),
        PathBuf::from("/usr/local/opt/llvm/bin"),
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
            return Some(candidate);
        }
    }
    None
}

fn run_tool(path: &Path, args: &[&str], what: &str) -> Result<(), String> {
    let output = Command::new(path)
        .args(args)
        .output()
        .map_err(|e| format!("failed to run {what} ({}): {e}", path.display()))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        return Err(format!(
            "{what} failed with {}: {}{}",
            output.status,
            stderr.trim(),
            if stdout.trim().is_empty() {
                String::new()
            } else {
                format!("\n{}", stdout.trim())
            }
        ));
    }
    Ok(())
}

/// Compile `input` to a native executable at `output`.
pub fn build_file(input: &str, output: &str) -> Result<(), String> {
    let (program, _base_dir) = load_and_analyze(input)?;

    let codegen = crate::codegen::Codegen::new("main");
    let ir = codegen
        .finish(&program)
        .map_err(|d| format!("{input}: {d}"))?;

    let tmp = TempDir::new("shakespeare-build")?;
    let ll_path = tmp.path.join("main.ll");
    let opt_ll_path = tmp.path.join("main.opt.ll");
    let obj_path = tmp.path.join("main.o");
    let rt_path = tmp.path.join("liblipogram_rt.a");

    fs::write(&ll_path, &ir).map_err(|e| format!("write LLVM IR failed: {e}"))?;
    fs::write(&rt_path, RUNTIME_LIBRARY)
        .map_err(|e| format!("write runtime library failed: {e}"))?;

    // Optimise the IR when the optional optimiser is available. If `opt`
    // exists but rejects valid IR, report the failure rather than hiding it.
    let ir_for_codegen = if let Some(opt) = find_tool("opt") {
        let ll_str = ll_path.to_string_lossy().to_string();
        let opt_str = opt_ll_path.to_string_lossy().to_string();
        run_tool(
            &opt,
            &[&ll_str, "-O2", "-o", &opt_str],
            "LLVM optimiser (opt)",
        )?;
        opt_ll_path
    } else {
        eprintln!("shakespeare: warning: `opt` not found; emitting unoptimised code");
        ll_path.clone()
    };

    let llc = find_tool("llc").ok_or_else(|| {
        "LLVM `llc` tool not found; set SHAKESPEARE_LLVM_BIN or add LLVM to PATH".to_string()
    })?;
    let ir_str = ir_for_codegen.to_string_lossy().to_string();
    let obj_str = obj_path.to_string_lossy().to_string();
    run_tool(
        &llc,
        &[&ir_str, "-filetype=obj", "-o", &obj_str],
        "LLVM code generator (llc)",
    )?;

    let clang = find_tool("clang").ok_or_else(|| {
        "C linker driver `clang` not found; set SHAKESPEARE_LLVM_BIN or add clang to PATH"
            .to_string()
    })?;

    if let Some(parent) = Path::new(output).parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("cannot create output directory {}: {e}", parent.display()))?;
        }
    }

    let obj_str = obj_path.to_string_lossy().to_string();
    let rt_str = rt_path.to_string_lossy().to_string();
    let mut link = Command::new(&clang);
    link.arg(&obj_str).arg(&rt_str).arg("-o").arg(output);
    if cfg!(target_os = "macos") {
        if let Ok(sdk) = Command::new("xcrun")
            .args(["--sdk", "macosx", "--show-sdk-path"])
            .output()
        {
            if sdk.status.success() {
                let sdk_path = String::from_utf8_lossy(&sdk.stdout).trim().to_string();
                if !sdk_path.is_empty() {
                    link.arg("-isysroot").arg(sdk_path);
                }
            }
        }
    }
    if cfg!(target_os = "linux") {
        link.arg("-lpthread").arg("-ldl").arg("-lm");
    }
    let link_output = link
        .output()
        .map_err(|e| format!("failed to run clang ({}): {e}", clang.display()))?;
    if !link_output.status.success() {
        return Err(format!(
            "link failed: {}",
            String::from_utf8_lossy(&link_output.stderr).trim()
        ));
    }
    Ok(())
}

fn run_file(input: &str) -> Result<ExitCode, String> {
    let tmp = TempDir::new("shakespeare-run")?;
    let exe = tmp.path.join("program");
    build_file(input, &exe.to_string_lossy())?;
    let status = Command::new(&exe)
        .status()
        .map_err(|e| format!("run failed: {e}"))?;
    match status.code() {
        Some(code) => Ok(ExitCode::from((code & 0xff) as u8)),
        None => Ok(ExitCode::FAILURE),
    }
}

fn check(input: &str) -> Result<(), String> {
    let (program, _base_dir) = load_and_analyze(input)?;
    // Run code generation too so diagnostics that only exist at codegen time
    // (for example break outside a loop or unsupported statements) are caught
    // without invoking LLVM.
    let codegen = crate::codegen::Codegen::new("main");
    codegen
        .finish(&program)
        .map_err(|d| format!("{input}: {d}"))?;
    println!("{input}: OK");
    Ok(())
}
