//! One-time move of the data folder from `~/.hive` (the app's old name) to `~/.mirai`.
//! Runs at start, before anything opens a file in the folder.

use std::path::Path;

/// Saved files that hold full paths into the data folder.
const FILES_WITH_PATHS: [&str; 4] = ["agents.json", "threads.json", "recent_files.json", "rules.md"];

/// Moves `~/.hive` to `~/.mirai` when only the old folder exists. Returns a line for the app log.
pub fn move_old_data_folder() -> Option<String> {
    if std::env::var("MIRAI_HOME").is_ok() {
        return None;
    }
    let old_folder = crate::home_dir().join(".hive");
    let new_folder = crate::home_dir().join(".mirai");
    if new_folder.exists() || !old_folder.is_dir() {
        return None;
    }
    if let Err(error) = std::fs::rename(&old_folder, &new_folder) {
        return Some(format!("could not move {} to {}: {error}", old_folder.display(), new_folder.display()));
    }
    for name in FILES_WITH_PATHS {
        point_paths_at_new_folder(&new_folder.join(name));
    }
    Some(format!("moved {} to {}", old_folder.display(), new_folder.display()))
}

fn point_paths_at_new_folder(file: &Path) {
    let Ok(text) = std::fs::read_to_string(file) else { return };
    let updated = rename_path_like_occurrences(&text);
    if updated != text {
        let _ = std::fs::write(file, updated);
    }
}

/// Renames `.hive` only when it is a whole path part: after `\` or `/`, before `\`, `/` or `"`.
fn rename_path_like_occurrences(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(position) = rest.find(".hive") {
        let (before, after) = (&rest[..position], &rest[position + ".hive".len()..]);
        let after_separator = before.ends_with('\\') || before.ends_with('/');
        let before_boundary = after.starts_with(['\\', '/', '"']);
        result.push_str(before);
        result.push_str(if after_separator && before_boundary { ".mirai" } else { ".hive" });
        rest = after;
    }
    result.push_str(rest);
    result
}

#[cfg(test)]
mod tests {
    use super::rename_path_like_occurrences;

    #[::core::prelude::v1::test]
    fn renames_only_path_parts() {
        let text = r#"{"a":"C:\\Users\\x\\.hive\\logs","b":"C:/Users/x/.hive/f","c":"C:\\u\\.hive","note":"my.hive file","d":"x.hive"}"#;
        let expected = r#"{"a":"C:\\Users\\x\\.mirai\\logs","b":"C:/Users/x/.mirai/f","c":"C:\\u\\.mirai","note":"my.hive file","d":"x.hive"}"#;
        assert_eq!(rename_path_like_occurrences(text), expected);
    }
}
