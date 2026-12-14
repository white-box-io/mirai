//! rustfmt (.rs) and black (.py): run from PATH, text in on stdin, formatted text out on stdout.

use std::path::Path;
use std::process::Command;
use std::sync::OnceLock;

fn on_path(program: &str) -> bool {
    let mut command = Command::new("where");
    command.arg(program);
    hide_window(&mut command);
    command.output().map(|output| output.status.success()).unwrap_or(false)
}

fn hide_window(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = command;
}

pub fn rustfmt_on_path() -> bool {
    static FOUND: OnceLock<bool> = OnceLock::new();
    *FOUND.get_or_init(|| on_path("rustfmt"))
}

pub fn black_on_path() -> bool {
    static FOUND: OnceLock<bool> = OnceLock::new();
    *FOUND.get_or_init(|| on_path("black"))
}

pub fn format_rust(file: &Path, text: &str) -> Result<Option<String>, String> {
    let mut command = Command::new("rustfmt");
    command.args(["--edition", "2021"]);
    run_on_stdin(command, file, "rustfmt", text)
}

pub fn format_python(file: &Path, text: &str) -> Result<Option<String>, String> {
    let mut command = Command::new("black");
    command.args(["--quiet", "-"]);
    run_on_stdin(command, file, "black", text)
}

fn run_on_stdin(mut command: Command, file: &Path, name: &str, text: &str) -> Result<Option<String>, String> {
    if let Some(folder) = file.parent().filter(|folder| folder.is_dir()) {
        command.current_dir(folder);
    }
    hide_window(&mut command);
    let output = crate::process_limit::run_limited(command, Some(text.as_bytes().to_vec()), crate::process_limit::FORMATTER_LIMIT).map_err(|error| format!("{name}: {error}"))?;
    if !output.status.success() {
        return Err(format!("{name}: {}", first_error_line(&output.stderr)));
    }
    Ok(Some(String::from_utf8_lossy(&output.stdout).into_owned()))
}

fn first_error_line(stderr: &[u8]) -> String {
    let text = String::from_utf8_lossy(stderr);
    text.lines().find(|line| !line.trim().is_empty()).unwrap_or("failed").trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::first_error_line;

    #[::core::prelude::v1::test]
    fn error_line_skips_blank_lines() {
        assert_eq!(first_error_line(b"\n  \n error: bad token \nmore"), "error: bad token");
    }

    #[::core::prelude::v1::test]
    fn error_line_has_fallback() {
        assert_eq!(first_error_line(b""), "failed");
    }
}
