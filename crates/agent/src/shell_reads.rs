//! Files an agent read through shell commands (Codex `Get-Content`, `cat`, `type`, `sed -n`, `head`),
//! which send no read locations. Only words after a reading command that name an existing file inside
//! the thread's folder count, so a search pattern or a script never shows up as a read.

use std::path::{Path, PathBuf};

/// Commands that print a file's text.
const READERS: [&str; 11] = ["get-content", "gc", "cat", "type", "more", "less", "head", "tail", "sed", "bat", "nl"];
/// Reads named in one command at most.
const MAX_FILES: usize = 12;

/// The files `command` reads, as full paths, inside `folder`.
pub fn files_read_by_command(folder: &str, command: &str) -> Vec<String> {
    let folder_path = Path::new(folder);
    if folder.trim().is_empty() || !folder_path.is_dir() {
        return Vec::new();
    }
    let folder_lower = folder.replace('/', "\\").trim_end_matches('\\').to_lowercase();
    let mut found: Vec<String> = Vec::new();
    let mut reading = false;
    for word in words(command) {
        let Some(word) = word else {
            reading = false;
            continue;
        };
        let lower = word.to_lowercase();
        let name = lower.rsplit(['\\', '/']).next().unwrap_or(&lower).trim_end_matches(".exe");
        if READERS.contains(&name) {
            reading = true;
            continue;
        }
        if !reading || word.starts_with('-') || word.len() > 400 {
            continue;
        }
        let candidate = PathBuf::from(&word);
        let full = if candidate.is_absolute() { candidate } else { folder_path.join(candidate) };
        let full_text = full.to_string_lossy().replace('/', "\\");
        if !full_text.to_lowercase().starts_with(&folder_lower) || !full.is_file() {
            continue;
        }
        if !found.contains(&full_text) {
            found.push(full_text);
            if found.len() >= MAX_FILES {
                break;
            }
        }
    }
    found
}

/// The command's words with quotes taken off; None marks a break between commands (`|`, `;`, `&`, a
/// new line), after which a reading command no longer applies.
fn words(command: &str) -> Vec<Option<String>> {
    let mut out = Vec::new();
    let mut current = String::new();
    let flush = |current: &mut String, out: &mut Vec<Option<String>>| {
        let word = current.trim_matches(|c: char| c == ',' || c == '(' || c == ')' || c == '{' || c == '}').to_string();
        if !word.is_empty() {
            out.push(Some(word));
        }
        current.clear();
    };
    for character in command.chars() {
        match character {
            '"' | '\'' | '`' => {}
            '|' | ';' | '&' | '\n' | '\r' => {
                flush(&mut current, &mut out);
                out.push(None);
            }
            character if character.is_whitespace() => flush(&mut current, &mut out),
            character => current.push(character),
        }
    }
    flush(&mut current, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_in_powershell_and_unix_commands_are_found_inside_the_folder_only() {
        let folder = std::env::temp_dir().join(format!("mirai-shell-reads-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("src")).unwrap();
        std::fs::write(folder.join("src").join("a.rs"), "a").unwrap();
        std::fs::write(folder.join("notes.md"), "n").unwrap();
        let root = folder.to_string_lossy().into_owned();
        let full = |relative: &str| folder.join(relative).to_string_lossy().replace('/', "\\");

        let pwsh = r#""C:\Program Files\PowerShell\7\pwsh.exe" -Command "Get-Content -Path 'src\a.rs' -TotalCount 80""#;
        assert_eq!(files_read_by_command(&root, pwsh), [full("src\\a.rs")]);
        assert_eq!(files_read_by_command(&root, "sed -n '1,120p' src/a.rs && cat notes.md"), [full("src/a.rs"), full("notes.md")]);
        assert_eq!(files_read_by_command(&root, &format!("type {}", full("notes.md"))), [full("notes.md")]);

        assert!(files_read_by_command(&root, "rg -n read src").is_empty(), "a search is no read");
        assert!(files_read_by_command(&root, "echo notes.md | cargo test").is_empty(), "a file named outside a reading command is no read");
        assert!(files_read_by_command(&root, "cat src/missing.rs").is_empty());
        assert!(files_read_by_command(&root, r"type C:\Windows\win.ini").is_empty(), "files outside the folder are left out");
        let _ = std::fs::remove_dir_all(&folder);
    }
}
