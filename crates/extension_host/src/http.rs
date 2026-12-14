//! HTTP through curl.exe (ships with Windows 10); the workspace has no HTTP crate.

use anyhow::{Context, Result, bail};
use std::path::Path;
use std::process::Command;

const USER_AGENT: &str = "Mirai";

pub fn get_github_json(url: &str) -> Result<Vec<u8>> {
    let mut command = curl_command(url);
    command.args(["-H", "Accept: application/vnd.github+json"]);
    let output = command.output().context("could not start curl.exe")?;
    if !output.status.success() {
        bail!("request failed: {}", String::from_utf8_lossy(&output.stderr).trim());
    }
    Ok(output.stdout)
}

pub fn get_bytes(url: &str) -> Result<Vec<u8>> {
    let output = curl_command(url).output().context("could not start curl.exe")?;
    if !output.status.success() {
        bail!("request failed: {}", String::from_utf8_lossy(&output.stderr).trim());
    }
    Ok(output.stdout)
}

pub fn download_to_file(url: &str, target: &Path) -> Result<()> {
    let mut command = curl_command(url);
    command.arg("-o").arg(target);
    let output = command.output().context("could not start curl.exe")?;
    if !output.status.success() {
        bail!("download failed: {}", String::from_utf8_lossy(&output.stderr).trim());
    }
    Ok(())
}

fn curl_command(url: &str) -> Command {
    let mut command = Command::new("curl.exe");
    command.args(["-sS", "-f", "-L", "--max-time", "600", "-A", USER_AGENT]);
    command.arg(url);
    hide_window(&mut command);
    command
}

#[cfg(windows)]
pub fn hide_window(command: &mut Command) {
    use std::os::windows::process::CommandExt as _;
    command.creation_flags(0x0800_0000);
}

#[cfg(not(windows))]
pub fn hide_window(_: &mut Command) {}
