//! Plain host functions the wasm imports call; no wasm types here.

use crate::download::resolve_in_work_dir;
use crate::http::hide_window;
use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};
use std::process::Command;

pub struct ProcessOutput {
    pub status: Option<i32>,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

pub fn shell_env() -> Vec<(String, String)> {
    std::env::vars().collect()
}

pub fn read_worktree_file(worktree_root: &Path, relative: &str) -> Result<String> {
    let path = resolve_in_work_dir(worktree_root, relative)?;
    std::fs::read_to_string(&path).with_context(|| format!("could not read {relative}"))
}

/// First match on PATH, trying the PATHEXT endings on Windows.
pub fn which(binary_name: &str) -> Option<String> {
    let search_path = std::env::var_os("PATH")?;
    let endings = executable_endings();
    for folder in std::env::split_paths(&search_path) {
        for ending in &endings {
            let candidate = folder.join(format!("{binary_name}{ending}"));
            if candidate.is_file() {
                return Some(candidate.to_string_lossy().into_owned());
            }
        }
    }
    None
}

#[cfg(windows)]
fn executable_endings() -> Vec<String> {
    let configured = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".to_string());
    let mut endings = vec![String::new()];
    endings.extend(configured.split(';').filter(|ending| !ending.is_empty()).map(str::to_lowercase));
    endings
}

#[cfg(not(windows))]
fn executable_endings() -> Vec<String> {
    vec![String::new()]
}

pub fn run_command(program: &str, args: &[String], env: &[(String, String)], working_dir: &Path) -> Result<ProcessOutput> {
    let mut command = Command::new(program);
    command.args(args).envs(env.iter().map(|(key, value)| (key, value))).current_dir(working_dir);
    hide_window(&mut command);
    let output = command.output().with_context(|| format!("could not run {program}"))?;
    Ok(ProcessOutput { status: output.status.code(), stdout: output.stdout, stderr: output.stderr })
}

pub fn make_file_executable(work_dir: &Path, relative: &str) -> Result<()> {
    let path = resolve_in_work_dir(work_dir, relative)?;
    anyhow::ensure!(path.exists(), "{relative} does not exist");
    set_executable_bit(&path)
}

#[cfg(unix)]
fn set_executable_bit(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).context("could not change permissions")
}

#[cfg(not(unix))]
fn set_executable_bit(_: &Path) -> Result<()> {
    Ok(())
}

pub fn plain_get(url: &str) -> Result<Vec<u8>> {
    if !url.starts_with("https://") && !url.starts_with("http://") {
        bail!("only http(s) requests are allowed");
    }
    crate::http::get_bytes(url)
}

/// Absolute path for a command the extension returned relative to its work folder.
pub fn absolute_command_path(work_dir: &Path, program: &str) -> PathBuf {
    let path = Path::new(program);
    if path.is_absolute() { path.to_path_buf() } else { work_dir.join(path) }
}
