//! Needs the zig and gleam extensions installed under ~/.mirai/extensions and network access.
//! Run: cargo test -p extension_host --test installed_extensions -- --ignored --nocapture

use extension_host::language_server_command;
use std::process::Command;
use std::time::Instant;

fn resident_memory_kb() -> u64 {
    let filter = format!("PID eq {}", std::process::id());
    let output = Command::new("tasklist").args(["/FI", &filter, "/FO", "CSV", "/NH"]).output().expect("tasklist");
    let line = String::from_utf8_lossy(&output.stdout).to_string();
    let digits: String = line.rsplit("\",\"").next().unwrap_or("").chars().filter(|letter| letter.is_ascii_digit()).collect();
    digits.parse().unwrap_or(0)
}

fn print_command_for(extension_id: &str, language_server_id: &str, language_name: &str) {
    let worktree = std::env::temp_dir().join("extension_host_test_worktree");
    std::fs::create_dir_all(&worktree).expect("temp worktree");
    let before = resident_memory_kb();
    let compile_started = Instant::now();
    extension_host::preload_extension(extension_id).expect("compile");
    println!("[{extension_id}] compile only: {:?}, RSS after compile {} KB", compile_started.elapsed(), resident_memory_kb());
    let started = Instant::now();
    let result = language_server_command(extension_id, language_server_id, language_name, &worktree);
    let elapsed = started.elapsed();
    let after = resident_memory_kb();
    println!("[{extension_id}] result: {result:?}");
    println!("[{extension_id}] first call (compile + instantiate + run): {elapsed:?}");
    println!("[{extension_id}] RSS before {before} KB, after {after} KB, increase {} KB", after.saturating_sub(before));
    let second_started = Instant::now();
    let second = language_server_command(extension_id, language_server_id, language_name, &worktree);
    println!("[{extension_id}] second call (cached component): {:?}, ok = {}", second_started.elapsed(), second.is_ok());
}

#[::core::prelude::v1::test]
#[ignore]
fn zig_language_server_command() {
    print_command_for("zig", "zls", "Zig");
}

#[::core::prelude::v1::test]
#[ignore]
fn gleam_language_server_command() {
    print_command_for("gleam", "gleam", "Gleam");
}
