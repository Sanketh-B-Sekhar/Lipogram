use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=src/runtime.rs");
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let runtime_src = manifest_dir.join("src").join("runtime.rs");
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let runtime_lib = out_dir.join("liblipogram_rt.a");
    let rustc = env::var("RUSTC").unwrap_or_else(|_| "rustc".to_string());

    let status = Command::new(&rustc)
        .arg(&runtime_src)
        .arg("--crate-name")
        .arg("lipogram_rt")
        .arg("--crate-type=staticlib")
        .arg("--edition=2021")
        .arg("-C")
        .arg("opt-level=2")
        .arg("-o")
        .arg(&runtime_lib)
        .status()
        .unwrap_or_else(|e| panic!("failed to run rustc for runtime library: {e}"));
    if !status.success() {
        panic!(
            "failed to compile Lipogram runtime library {}",
            runtime_src.display()
        );
    }
}
