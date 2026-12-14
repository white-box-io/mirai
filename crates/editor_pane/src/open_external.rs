//! Opens a file in the system's default program without a shell, so `&`, `^` or `%` in a path stay plain characters.

use std::path::Path;
use std::process::Command;

#[cfg(windows)]
pub fn open_in_default_program(path: &Path) {
    let _ = Command::new("explorer").arg(path).spawn();
}

#[cfg(target_os = "macos")]
pub fn open_in_default_program(path: &Path) {
    let _ = Command::new("open").arg(path).spawn();
}

#[cfg(all(not(windows), not(target_os = "macos")))]
pub fn open_in_default_program(path: &Path) {
    let _ = Command::new("xdg-open").arg(path).spawn();
}
