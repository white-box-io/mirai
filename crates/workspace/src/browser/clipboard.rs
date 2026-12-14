//! Puts an image file on the Windows clipboard (bitmap and PNG formats) through PowerShell, so a page can paste it.

use std::io::Write;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};

const SCRIPT: &str = include_str!("scripts/set_clipboard_image.ps1");
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub(crate) fn copy_image(path: &str) -> Result<(), String> {
    if !Path::new(path).is_file() {
        return Err(format!("no file at {path}"));
    }
    let mut child = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-STA", "-ExecutionPolicy", "Bypass", "-Command", "-"])
        .env("MIRAI_PASTE_PATH", path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|error| format!("could not start PowerShell: {error}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(SCRIPT.as_bytes()).map_err(|error| error.to_string())?;
    }
    let output = child.wait_with_output().map_err(|error| error.to_string())?;
    if output.status.success() {
        return Ok(());
    }
    Err(format!("clipboard copy failed: {}", String::from_utf8_lossy(&output.stderr).trim()))
}
