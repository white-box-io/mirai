//! GETs through curl.exe, as the Zed extension crate does, so this crate needs no network library.

use anyhow::{Context, Result, bail};
use std::process::Command;

/// GET through curl.exe (ships with Windows 10). `query` pairs are URL-encoded by curl.
pub(crate) fn get_bytes(url: &str, query: &[(&str, &str)]) -> Result<Vec<u8>> {
    get_bytes_with_headers(url, query, &[])
}

pub(crate) fn get_bytes_with_headers(url: &str, query: &[(&str, &str)], headers: &[(&str, &str)]) -> Result<Vec<u8>> {
    let mut command = Command::new(if cfg!(windows) { "curl.exe" } else { "curl" });
    // No total time limit: platform builds (Kilo Code, PHP Tools) are 150 MB and more. A download that stalls
    // (under 1 KB/s for a minute) stops instead.
    command.args(["-sS", "-f", "-L", "--connect-timeout", "20", "--speed-limit", "1024", "--speed-time", "60", "--retry", "2"]);
    if !query.is_empty() {
        command.arg("-G");
        for (key, value) in query {
            command.arg("--data-urlencode").arg(format!("{key}={value}"));
        }
    }
    for (name, value) in headers { command.arg("-H").arg(format!("{name}: {value}")); }
    command.arg(url);
    hide_window(&mut command);
    let output = command.output().context("could not start curl.exe")?;
    if !output.status.success() {
        bail!("request failed: {}", String::from_utf8_lossy(&output.stderr).trim());
    }
    Ok(output.stdout)
}

#[cfg(windows)]
fn hide_window(command: &mut Command) {
    use std::os::windows::process::CommandExt as _;
    command.creation_flags(0x0800_0000);
}

#[cfg(not(windows))]
fn hide_window(_: &mut Command) {}
