//! The project's file list: walking the folders and keeping the last few lists.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};

const MAX_FILES: usize = 50_000;
const SKIPPED_FOLDERS: [&str; 2] = [".git", "node_modules"];

const MAX_CACHED_FILE_LISTS: usize = 3;
static FILE_LISTS: LazyLock<Mutex<FileLists>> = LazyLock::new(Default::default);

#[derive(Default)]
struct FileLists {
    entries: HashMap<PathBuf, Arc<Vec<String>>>,
    order: VecDeque<PathBuf>,
}

pub(super) fn cached_files(root: &Path) -> Option<Arc<Vec<String>>> {
    let mut lists = FILE_LISTS.lock().ok()?;
    let files = lists.entries.get(root).cloned()?;
    lists.touch(root);
    Some(files)
}

pub(super) fn store_files(root: &Path, files: Arc<Vec<String>>) {
    if let Ok(mut lists) = FILE_LISTS.lock() {
        lists.entries.insert(root.to_path_buf(), files);
        lists.touch(root);
        while lists.entries.len() > MAX_CACHED_FILE_LISTS {
            let Some(oldest) = lists.order.pop_front() else { break };
            lists.entries.remove(&oldest);
        }
    }
}

impl FileLists {
    fn touch(&mut self, root: &Path) {
        self.order.retain(|known| known != root);
        self.order.push_back(root.to_path_buf());
    }
}

/// Forgets the cached file lists, so the next Ctrl+P reads the folders again (the exclude list changed).
pub(crate) fn forget_cached_file_lists() {
    if let Ok(mut lists) = FILE_LISTS.lock() {
        lists.entries.clear();
        lists.order.clear();
    }
}

pub(super) fn walk_files(root: &Path) -> Vec<String> {
    let exclude = project_panel::ExcludeSnapshot::for_root(root);
    let walker = ignore::WalkBuilder::new(root)
        .hidden(false)
        .require_git(false)
        .filter_entry(move |entry| {
            let skipped = SKIPPED_FOLDERS.iter().any(|skipped| entry.file_name() == *skipped);
            !skipped && !exclude.is_excluded(entry.path(), entry.file_type().is_some_and(|kind| kind.is_dir()))
        })
        .build();
    let mut files: Vec<String> = walker
        .flatten()
        .filter(|entry| entry.file_type().is_some_and(|kind| kind.is_file()))
        .filter_map(|entry| entry.path().strip_prefix(root).ok().map(|relative| relative.to_string_lossy().replace('\\', "/")))
        .take(MAX_FILES)
        .collect();
    files.sort();
    files
}
