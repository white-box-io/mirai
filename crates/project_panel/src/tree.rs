//! The flat list of rows the panel shows: only the folders the user opened are read from disk.
//! Gitignored paths stay in the list, marked `ignored` so the row can be drawn dimmed, like VS Code.

use ignore::{DirEntry, WalkBuilder};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct Entry {
    pub path: PathBuf,
    pub depth: usize,
    pub is_dir: bool,
    pub ignored: bool,
}

pub fn visible_entries(root: &Path, expanded: &HashSet<PathBuf>) -> Vec<Entry> {
    let mut entries = Vec::new();
    push_children(root, root, 0, false, expanded, &mut entries);
    entries
}

fn push_children(root: &Path, folder: &Path, depth: usize, folder_ignored: bool, expanded: &HashSet<PathBuf>, entries: &mut Vec<Entry>) {
    for child in read_children(folder, depth, folder_ignored) {
        if crate::files_exclude::is_excluded(root, &child.path, child.is_dir) {
            continue;
        }
        let open = child.is_dir && expanded.contains(&child.path);
        let path = child.path.clone();
        let child_ignored = child.ignored;
        entries.push(child);
        if open {
            push_children(root, &path, depth + 1, child_ignored, expanded, entries);
        }
    }
}

/// One level of `folder`, without `.git`: folders first, then files, A to Z.
/// Everything inside an ignored folder counts as ignored too.
fn read_children(folder: &Path, depth: usize, folder_ignored: bool) -> Vec<Entry> {
    let kept_by_gitignore = if folder_ignored { HashSet::new() } else { paths_kept_by_gitignore(folder) };
    let mut children: Vec<Entry> = one_level_walker(folder, false)
        .flatten()
        .filter(|entry| entry.depth() == 1)
        .map(|entry| Entry {
            is_dir: entry.file_type().is_some_and(|kind| kind.is_dir()),
            ignored: folder_ignored || !kept_by_gitignore.contains(entry.path()),
            path: entry.into_path(),
            depth,
        })
        .collect();
    children.sort_by_cached_key(|entry| (!entry.is_dir, name_of(&entry.path).to_lowercase()));
    children
}

fn paths_kept_by_gitignore(folder: &Path) -> HashSet<PathBuf> {
    one_level_walker(folder, true).flatten().filter(|entry| entry.depth() == 1).map(DirEntry::into_path).collect()
}

fn one_level_walker(folder: &Path, use_ignore_rules: bool) -> ignore::Walk {
    WalkBuilder::new(folder)
        .max_depth(Some(1))
        .standard_filters(use_ignore_rules)
        .hidden(false)
        .require_git(false)
        .filter_entry(|entry| entry.file_name() != ".git")
        .build()
}

pub fn name_of(path: &Path) -> String {
    path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_else(|| path.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("mirai-tree-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    #[test]
    fn folders_come_first_and_git_is_hidden() {
        let root = temp_root("order");
        std::fs::create_dir_all(root.join(".git")).unwrap();
        std::fs::create_dir_all(root.join("zeta")).unwrap();
        std::fs::write(root.join("Alpha.txt"), "a").unwrap();
        std::fs::write(root.join("beta.txt"), "b").unwrap();
        let names: Vec<String> = visible_entries(&root, &HashSet::new()).iter().map(|entry| name_of(&entry.path)).collect();
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(names, ["zeta", "Alpha.txt", "beta.txt"]);
    }

    #[test]
    fn gitignored_paths_are_listed_and_marked() {
        let root = temp_root("ignored");
        std::fs::write(root.join(".gitignore"), "target/\n*.log\n").unwrap();
        std::fs::create_dir_all(root.join("target").join("debug")).unwrap();
        std::fs::write(root.join("run.log"), "x").unwrap();
        std::fs::write(root.join("main.rs"), "x").unwrap();
        let expanded: HashSet<PathBuf> = [root.join("target")].into_iter().collect();
        let entries = visible_entries(&root, &expanded);
        std::fs::remove_dir_all(&root).unwrap();
        let ignored_of = |name: &str| entries.iter().find(|entry| name_of(&entry.path) == name).map(|entry| entry.ignored);
        assert_eq!(ignored_of("target"), Some(true));
        assert_eq!(ignored_of("debug"), Some(true));
        assert_eq!(ignored_of("run.log"), Some(true));
        assert_eq!(ignored_of("main.rs"), Some(false));
        assert_eq!(ignored_of(".gitignore"), Some(false));
    }
}
