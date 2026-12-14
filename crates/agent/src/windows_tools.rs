//! A short note for every worker session: this PC is Windows, which shell to use, and which command-line
//! tools are really installed, so workers stop calling Unix commands or tools that are not there.

use std::sync::OnceLock;

use crate::settings::program_exists;

/// (program file, name shown to the worker). Checked once per run on PATH.
const TOOLS: [(&str, &str); 12] = [
    ("git.exe", "git"),
    ("node.exe", "node"),
    ("npm.cmd", "npm"),
    ("python.exe", "python"),
    ("py.exe", "py"),
    ("php.exe", "php"),
    ("composer.bat", "composer"),
    ("cargo.exe", "cargo"),
    ("mysql.exe", "mysql"),
    ("curl.exe", "curl.exe"),
    ("rg.exe", "rg"),
    ("bash.exe", "bash"),
];

/// The note, built on first use.
pub fn session_note() -> &'static str {
    static NOTE: OnceLock<String> = OnceLock::new();
    NOTE.get_or_init(|| {
        let installed: Vec<&str> = TOOLS.iter().filter(|(file, _)| program_exists(file)).map(|(_, name)| *name).collect();
        let missing: Vec<&str> = TOOLS.iter().filter(|(file, _)| !program_exists(file)).map(|(_, name)| *name).collect();
        note_for(program_exists("pwsh.exe"), &installed, &missing)
    })
}

fn note_for(has_pwsh: bool, installed: &[&str], missing: &[&str]) -> String {
    let shell = if has_pwsh {
        "PowerShell 7 (pwsh): `&&` and `||` work"
    } else {
        "Windows PowerShell 5.1: no `&&` or `||`, chain commands with `;` and check `$?`"
    };
    let mut note = format!(
        "- This PC runs Windows. Run commands in {shell}. Use PowerShell syntax: Get-ChildItem, Test-Path, Remove-Item -Recurse -Force, \
$env:NAME, 2>$null. No Unix commands (ls -la, rm -rf, grep, cat <<EOF, export, touch, sed -i). Quote paths with spaces. \
Write files with your file tools, not with shell redirection."
    );
    if !installed.is_empty() {
        note.push_str(&format!("\n- Installed command-line tools: {}.", installed.join(", ")));
    }
    if !missing.is_empty() {
        note.push_str(&format!(" Not installed, do not call them: {}.", missing.join(", ")));
    }
    note
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn note_names_the_shell_and_the_tools() {
        let note = note_for(false, &["git", "node"], &["php"]);
        assert!(note.contains("Windows PowerShell 5.1"));
        assert!(note.contains("Installed command-line tools: git, node."));
        assert!(note.contains("do not call them: php."));
        assert!(note_for(true, &[], &[]).contains("PowerShell 7"));
    }
}
