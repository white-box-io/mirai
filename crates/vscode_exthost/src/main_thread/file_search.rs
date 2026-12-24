//! `MainThreadWorkspace.$checkExists`: whether any file under the workspace folders matches one of the globs
//! (`workspaceContains:` activation and extensions probing for a config file).

use std::path::Path;

use crate::features::glob::glob_matches;

/// Folders never walked: they hold no project files an extension looks for, and can be huge.
const SKIPPED: [&str; 4] = [".git", "node_modules", "target", "vendor"];
/// Entries looked at per call at most, so a huge folder can't stall the host's other calls.
const MAX_ENTRIES: usize = 50_000;

/// True at the first file (relative path, `/` separators) matching one of `includes`.
pub fn any_file_matches(folders: &[impl AsRef<Path>], includes: &[String]) -> bool {
    if includes.is_empty() {
        return false;
    }
    let mut seen = 0;
    folders.iter().any(|folder| walk(folder.as_ref(), folder.as_ref(), includes, &mut seen))
}

fn walk(root: &Path, folder: &Path, includes: &[String], seen: &mut usize) -> bool {
    let Ok(entries) = std::fs::read_dir(folder) else { return false };
    for entry in entries.flatten() {
        *seen += 1;
        if *seen > MAX_ENTRIES {
            return false;
        }
        let path = entry.path();
        let Ok(kind) = entry.file_type() else { continue };
        if kind.is_dir() {
            let skip = entry.file_name().to_str().is_some_and(|name| SKIPPED.contains(&name));
            if !skip && walk(root, &path, includes, seen) {
                return true;
            }
        } else if let Ok(relative) = path.strip_prefix(root) {
            let relative = relative.to_string_lossy().replace('\\', "/");
            if includes.iter().any(|pattern| glob_matches(pattern, &relative)) {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_a_matching_file_and_skips_dependency_folders() {
        let root = std::env::temp_dir().join(format!("mirai-check-exists-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::create_dir_all(root.join("node_modules/pkg")).unwrap();
        std::fs::write(root.join("src/app.ts"), "").unwrap();
        std::fs::write(root.join("node_modules/pkg/.eslintrc.json"), "").unwrap();
        let folders = [root.clone()];
        assert!(any_file_matches(&folders, &["**/*.ts".to_string()]));
        assert!(any_file_matches(&folders, &["src/*.ts".to_string()]));
        assert!(!any_file_matches(&folders, &["**/.eslintrc.json".to_string()]));
        assert!(!any_file_matches(&folders, &[]));
        let _ = std::fs::remove_dir_all(&root);
    }
}
