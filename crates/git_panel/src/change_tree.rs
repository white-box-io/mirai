//! Turns the flat changed-file list into Zed-style rows: a Tracked and an Untracked section,
//! each a folder tree. A folder with one sub-folder and no files of its own folds into it ("src/utils").

use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Section {
    Tracked,
    Untracked,
}

impl Section {
    pub fn title(self) -> &'static str {
        match self {
            Section::Tracked => "Tracked",
            Section::Untracked => "Untracked",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChangeRow {
    Header { section: Section, count: usize },
    Folder { section: Section, path: String, label: String, depth: usize },
    /// `index` points into the changed-file list.
    File { index: usize, depth: usize },
}

#[derive(Default)]
struct Folder {
    folders: BTreeMap<String, Folder>,
    files: Vec<(String, usize)>,
}

impl Folder {
    fn insert(&mut self, parts: &[&str], name: &str, index: usize) {
        match parts.split_first() {
            Some((first, rest)) => self.folders.entry((*first).to_string()).or_default().insert(rest, name, index),
            None => self.files.push((name.to_string(), index)),
        }
    }
}

/// `files` holds (relative path, untracked) in list order. Collapsed sections show only their header.
pub fn build_rows(files: &[(&str, bool)], collapsed: &[Section]) -> Vec<ChangeRow> {
    let mut rows = Vec::new();
    for section in [Section::Tracked, Section::Untracked] {
        let in_section: Vec<(usize, &str)> =
            files.iter().enumerate().filter(|(_, (_, untracked))| *untracked == (section == Section::Untracked)).map(|(index, (path, _))| (index, *path)).collect();
        if in_section.is_empty() {
            continue;
        }
        rows.push(ChangeRow::Header { section, count: in_section.len() });
        if collapsed.contains(&section) {
            continue;
        }
        let mut root = Folder::default();
        for (index, path) in in_section {
            let parts: Vec<&str> = path.split('/').collect();
            let (name, folders) = parts.split_last().map_or((path, &[][..]), |(name, folders)| (*name, folders));
            root.insert(folders, name, index);
        }
        push_folder(&root, section, "", 0, &mut rows);
    }
    rows
}

fn push_folder(folder: &Folder, section: Section, prefix: &str, depth: usize, rows: &mut Vec<ChangeRow>) {
    for (name, child) in &folder.folders {
        let (label, deepest) = fold_single_chain(name, child);
        let path = if prefix.is_empty() { label.clone() } else { format!("{prefix}/{label}") };
        rows.push(ChangeRow::Folder { section, path: path.clone(), label, depth });
        push_folder(deepest, section, &path, depth + 1, rows);
    }
    let mut files = folder.files.clone();
    files.sort();
    rows.extend(files.into_iter().map(|(_, index)| ChangeRow::File { index, depth }));
}

fn fold_single_chain<'a>(name: &str, folder: &'a Folder) -> (String, &'a Folder) {
    let mut label = name.to_string();
    let mut current = folder;
    while current.files.is_empty() && current.folders.len() == 1 {
        let Some((child_name, child)) = current.folders.iter().next() else { break };
        label = format!("{label}/{child_name}");
        current = child;
    }
    (label, current)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn groups_tracked_then_untracked_with_folders() {
        let files = [("src/services/coffee.ts", false), ("src/utils/monday.ts", false), ("src/utils/excuses.ts", true), ("readme.md", false)];
        let rows = build_rows(&files, &[]);
        assert_eq!(
            rows,
            vec![
                ChangeRow::Header { section: Section::Tracked, count: 3 },
                ChangeRow::Folder { section: Section::Tracked, path: "src".into(), label: "src".into(), depth: 0 },
                ChangeRow::Folder { section: Section::Tracked, path: "src/services".into(), label: "services".into(), depth: 1 },
                ChangeRow::File { index: 0, depth: 2 },
                ChangeRow::Folder { section: Section::Tracked, path: "src/utils".into(), label: "utils".into(), depth: 1 },
                ChangeRow::File { index: 1, depth: 2 },
                ChangeRow::File { index: 3, depth: 0 },
                ChangeRow::Header { section: Section::Untracked, count: 1 },
                ChangeRow::Folder { section: Section::Untracked, path: "src/utils".into(), label: "src/utils".into(), depth: 0 },
                ChangeRow::File { index: 2, depth: 1 },
            ]
        );
    }

    #[::core::prelude::v1::test]
    fn collapsed_section_shows_only_its_header() {
        let rows = build_rows(&[("a.txt", false), ("b.txt", true)], &[Section::Tracked]);
        assert_eq!(rows, vec![ChangeRow::Header { section: Section::Tracked, count: 1 }, ChangeRow::Header { section: Section::Untracked, count: 1 }, ChangeRow::File { index: 1, depth: 0 }]);
    }

    #[::core::prelude::v1::test]
    fn files_sort_by_name_inside_a_folder() {
        let rows = build_rows(&[("z.rs", false), ("a.rs", false)], &[]);
        assert_eq!(rows[1..], [ChangeRow::File { index: 1, depth: 0 }, ChangeRow::File { index: 0, depth: 0 }]);
    }
}
