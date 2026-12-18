//! `wsl.exe` commands that run a program inside a distro, and mapping paths in their output.

use std::process::Command;

use crate::paths::{WslPath, WslPathStyle, normalize_linux_path};

/// Runs `program args` inside `distro`, starting in `linux_cwd`.
pub struct WslCommand {
    pub distro: String,
    pub linux_cwd: String,
    pub program: String,
    pub args: Vec<String>,
}

impl WslCommand {
    pub fn new(distro: impl Into<String>, linux_cwd: impl Into<String>, program: impl Into<String>, args: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self { distro: distro.into(), linux_cwd: linux_cwd.into(), program: program.into(), args: args.into_iter().map(Into::into).collect() }
    }

    /// `wsl.exe -d <distro> --cd <cwd> -- <program> <args>`, with no console window.
    pub fn into_command(self) -> Command {
        let mut cmd = Command::new("wsl.exe");
        cmd.args(["-d", &self.distro, "--cd", &self.linux_cwd, "--", &self.program]);
        cmd.args(&self.args);
        hide_window(&mut cmd);
        cmd
    }
}

/// An interactive shell in `distro` at `linux_cwd`, for the terminal panel (keeps its console).
pub fn build_terminal_command(distro: &str, linux_cwd: &str) -> Command {
    let mut cmd = Command::new("wsl.exe");
    cmd.args(["-d", distro, "--cd", linux_cwd]);
    cmd
}

pub(crate) fn hide_window(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = cmd;
}

/// Turns absolute Linux paths in tool output (`/home/me/a.rs:12`) into Windows WSL paths so they
/// open in Mirai. A path must start the text or follow a space, quote or bracket, so URLs like
/// `https://x/y` are left alone. `:line:col` stays after the path.
pub fn linux_paths_to_windows(output: &str, distro: &str, style: WslPathStyle) -> String {
    let bytes = output.as_bytes();
    let mut out = String::with_capacity(output.len() + 64);
    let (mut last, mut i) = (0, 0);
    while i < bytes.len() {
        if bytes[i] == b'/' && starts_path(bytes, i) {
            let mut end = i + 1;
            while end < bytes.len() && is_path_byte(bytes[end]) {
                end += 1;
            }
            while end > i + 1 && bytes[end - 1] == b'.' {
                end -= 1;
            }
            out.push_str(&output[last..i]);
            out.push_str(&WslPath::new(distro, normalize_linux_path(&output[i..end])).to_windows_path(style));
            (last, i) = (end, end);
        } else {
            i += 1;
        }
    }
    out.push_str(&output[last..]);
    out
}

fn starts_path(bytes: &[u8], at: usize) -> bool {
    let next_ok = bytes.get(at + 1).is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-' | b'~'));
    let prev_ok = at == 0 || matches!(bytes[at - 1], b' ' | b'\t' | b'\n' | b'\r' | b'"' | b'\'' | b'`' | b'(' | b'[' | b'=' | b',');
    next_ok && prev_ok
}

fn is_path_byte(c: u8) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, b'/' | b'.' | b'-' | b'_' | b'~' | b'+' | b'@')
}

/// Turns Windows WSL paths for `distro` back into Linux paths, for arguments sent into the distro.
/// Only the path itself changes; other backslashes in the text stay.
pub fn windows_paths_to_linux(text: &str, distro: &str) -> String {
    let prefixes = [format!(r"\\wsl.localhost\{distro}"), format!(r"\\wsl$\{distro}")];
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    loop {
        let hit = prefixes.iter().filter_map(|p| rest.find(p.as_str()).map(|at| (at, p.len()))).min_by_key(|(at, _)| *at);
        let Some((at, prefix_len)) = hit else {
            out.push_str(rest);
            return out;
        };
        out.push_str(&rest[..at]);
        let after = &rest[at + prefix_len..];
        let end = after.find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '`' | ')' | ']' | ',')).unwrap_or(after.len());
        let tail = &after[..end];
        if tail.is_empty() || tail.starts_with('\\') {
            out.push('/');
            out.push_str(&tail.trim_start_matches('\\').replace('\\', "/"));
        } else {
            // A longer distro name that starts the same, like Ubuntu-22.04 for Ubuntu.
            out.push_str(&rest[at..at + prefix_len]);
            out.push_str(tail);
        }
        rest = &after[end..];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_args() {
        let cmd = WslCommand::new("Ubuntu", "/home/me/proj", "git", ["status", "--short"]).into_command();
        assert_eq!(cmd.get_program(), "wsl.exe");
        let args: Vec<_> = cmd.get_args().map(|a| a.to_string_lossy().into_owned()).collect();
        assert_eq!(args, ["-d", "Ubuntu", "--cd", "/home/me/proj", "--", "git", "status", "--short"]);
        let term: Vec<_> = build_terminal_command("Ubuntu", "/home/me").get_args().map(|a| a.to_string_lossy().into_owned()).collect();
        assert_eq!(term, ["-d", "Ubuntu", "--cd", "/home/me"]);
    }

    #[test]
    fn maps_linux_paths_in_output() {
        let out = linux_paths_to_windows("error at /home/me/a.rs:12:5, see /home/me/b.rs.", "Ubuntu", WslPathStyle::Localhost);
        assert_eq!(out, r"error at \\wsl.localhost\Ubuntu\home\me\a.rs:12:5, see \\wsl.localhost\Ubuntu\home\me\b.rs.");
    }

    #[test]
    fn leaves_urls_and_unicode_alone() {
        let text = "see https://example.com/a/b and ünïcode / here";
        assert_eq!(linux_paths_to_windows(text, "Ubuntu", WslPathStyle::Localhost), text);
        assert_eq!(linux_paths_to_windows("/", "Ubuntu", WslPathStyle::Localhost), "/");
        assert_eq!(linux_paths_to_windows("é /tmp/x", "U", WslPathStyle::Dollar), r"é \\wsl$\U\tmp\x");
    }

    #[test]
    fn maps_windows_paths_back() {
        let text = r#"open "\\wsl.localhost\Ubuntu\home\me\a.rs" and \\wsl$\Ubuntu\ but not C:\x\y"#;
        assert_eq!(windows_paths_to_linux(text, "Ubuntu"), r#"open "/home/me/a.rs" and / but not C:\x\y"#);
        let other = r"\\wsl.localhost\Ubuntu-22.04\home";
        assert_eq!(windows_paths_to_linux(other, "Ubuntu"), other);
    }
}
