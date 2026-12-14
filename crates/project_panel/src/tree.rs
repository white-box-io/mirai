//! The flat list of rows the panel shows: only the folders the user opened are read from disk.

use ignore::WalkBuilder;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct Entry {
    pub path: PathBuf,
    pub depth: usize,
    pub is_dir: bool,
}

pub fn visible_entries(root: &Path, expanded: &HashSet<PathBuf>) -> Vec<Entry> {
    let mut entries = Vec::new();
    push_children(root, 0, expanded, &mut entries);
    entries
}

fn push_children(folder: &Path, depth: usize, expanded: &HashSet<PathBuf>, entries: &mut Vec<Entry>) {
    for child in read_children(folder, depth) {
        let open = child.is_dir && expanded.contains(&child.path);
        let path = child.path.clone();
        entries.push(child);
        if open {
            push_children(&path, depth + 1, expanded, entries);
        }
    }
}

/// One level of `folder`, without `.git` and ignored paths: folders first, then files, A to Z.
fn read_children(folder: &Path, depth: usize) -> Vec<Entry> {
    let walker = WalkBuilder::new(folder)
        .max_depth(Some(1))
        .hidden(false)
        .require_git(false)
        .filter_entry(|entry| entry.file_name() != ".git")
        .build();
    let mut children: Vec<Entry> = walker
        .flatten()
        .filter(|entry| entry.depth() == 1)
        .map(|entry| Entry {
            is_dir: entry.file_type().is_some_and(|kind| kind.is_dir()),
            path: entry.into_path(),
            depth,
        })
        .collect();
    children.sort_by_cached_key(|entry| (!entry.is_dir, name_of(&entry.path).to_lowercase()));
    children
}

pub fn name_of(path: &Path) -> String {
    path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_else(|| path.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_come_first_and_git_is_hidden() {
        let root = std::env::temp_dir().join(format!("mirai-tree-test-{}", std::process::id()));
        std::fs::create_dir_all(root.join(".git")).unwrap();
        std::fs::create_dir_all(root.join("zeta")).unwrap();
        std::fs::write(root.join("Alpha.txt"), "a").unwrap();
        std::fs::write(root.join("beta.txt"), "b").unwrap();
        let names: Vec<String> = visible_entries(&root, &HashSet::new()).iter().map(|entry| name_of(&entry.path)).collect();
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(names, ["zeta", "Alpha.txt", "beta.txt"]);
    }
}
