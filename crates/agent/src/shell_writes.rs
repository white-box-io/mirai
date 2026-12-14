//! Files an agent wrote through shell commands (e.g. Codex `Set-Content`), which send no edit event.
//! Only files changed during the turn AND named in one of the thread's own commands count,
//! so parallel workers in the same folder never claim each other's files.

use std::path::Path;
use std::time::SystemTime;

const SKIPPED_FOLDERS: [&str; 9] = [".git", "node_modules", "target", "vendor", "dist", "build", ".next", ".venv", "__pycache__"];
const MAX_ENTRIES: usize = 20_000;

pub fn files_written_by_commands(folder: &str, since: SystemTime, commands: &[String]) -> Vec<String> {
    if commands.is_empty() {
        return Vec::new();
    }
    let commands_text = commands.join("\n").replace('/', "\\").to_lowercase();
    let mut changed = Vec::new();
    let mut seen_entries = 0;
    collect_changed_files(Path::new(folder), since, &mut changed, &mut seen_entries);
    changed
        .into_iter()
        .filter(|path| is_named_in(path, folder, &commands_text))
        .map(|path| path.to_string_lossy().into_owned())
        .collect()
}

fn collect_changed_files(folder: &Path, since: SystemTime, changed: &mut Vec<std::path::PathBuf>, seen_entries: &mut usize) {
    let Ok(entries) = std::fs::read_dir(folder) else { return };
    for entry in entries.flatten() {
        *seen_entries += 1;
        if *seen_entries > MAX_ENTRIES {
            return;
        }
        let Ok(file_type) = entry.file_type() else { continue };
        let name = entry.file_name();
        if file_type.is_dir() {
            if !SKIPPED_FOLDERS.iter().any(|skipped| name.eq_ignore_ascii_case(skipped)) {
                collect_changed_files(&entry.path(), since, changed, seen_entries);
            }
        } else if entry.metadata().and_then(|metadata| metadata.modified()).is_ok_and(|modified| modified >= since) {
            changed.push(entry.path());
        }
    }
}

fn is_named_in(path: &Path, folder: &str, commands_text: &str) -> bool {
    let full = path.to_string_lossy().replace('/', "\\").to_lowercase();
    let relative = path
        .strip_prefix(folder)
        .map(|relative| relative.to_string_lossy().replace('/', "\\").to_lowercase())
        .unwrap_or_default();
    commands_text.contains(&full) || (!relative.is_empty() && commands_text.contains(&relative))
}

#[cfg(test)]
mod tests {
    use super::is_named_in;
    use std::path::Path;

    #[test]
    fn only_files_named_in_commands_count() {
        let folder = r"F:\work\todo";
        let commands = r"set-content -literalpath 'f:\work\todo\index.html'
echo x > js\app.js";
        assert!(is_named_in(Path::new(r"F:\work\todo\index.html"), folder, commands));
        assert!(is_named_in(Path::new(r"F:\work\todo\js\app.js"), folder, commands));
        assert!(!is_named_in(Path::new(r"F:\work\todo\css\base.css"), folder, commands));
    }
}
