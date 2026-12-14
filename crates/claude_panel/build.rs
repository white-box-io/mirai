//! Builds `mirai-pty.exe` (crates/mirai_pty, its own small workspace) and puts it in OUT_DIR,
//! so mirai.exe can carry it inside and stay one file.

use std::path::PathBuf;
use std::process::Command;

fn main() {
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let pty_crate = manifest_dir.join("../mirai_pty");
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let target_dir = out_dir.join("mirai-pty-build");
    println!("cargo:rerun-if-changed={}", pty_crate.join("src").display());
    println!("cargo:rerun-if-changed={}", pty_crate.join("Cargo.toml").display());

    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let status = Command::new(cargo)
        .args(["build", "--release", "--manifest-path"])
        .arg(pty_crate.join("Cargo.toml"))
        .arg("--target-dir")
        .arg(&target_dir)
        .env_remove("CARGO_TARGET_DIR")
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .env_remove("RUSTFLAGS")
        .env_remove("CARGO_BUILD_TARGET")
        .status()
        .expect("run cargo for mirai-pty");
    assert!(status.success(), "building mirai-pty failed");
    std::fs::copy(target_dir.join("release/mirai-pty.exe"), out_dir.join("mirai-pty.exe")).expect("copy mirai-pty.exe");
}
