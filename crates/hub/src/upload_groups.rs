//! Files the threads changed in one project that are not on the server yet, one group per thread.
//! No server call: a file drops out once its current bytes were uploaded through Mirai.

use agent::brain::normalize;
use agent::thread::Thread;
use std::collections::HashSet;
use std::path::PathBuf;

pub const QUEUED_TITLE: &str = "Queued by agents";

fn inside(root: &str, path: &str) -> bool {
    let root = normalize(root);
    let path = normalize(path);
    path.len() > root.len() && path.starts_with(&root) && path[root.len()..].starts_with('\\')
}

/// (title, touched files) of the threads that are not archived: cheap to take while holding the hub lock.
pub fn touched_by_thread(threads: &[Thread]) -> Vec<(String, Vec<String>)> {
    threads.iter().filter(|thread| !thread.archived && !thread.files_touched.is_empty()).map(|thread| (thread.title.clone(), thread.files_touched.iter().cloned().collect())).collect()
}

/// (thread title, changed files) for each thread with something to upload, then the agents' queue.
/// Reads files from disk: call it off the UI thread.
pub fn upload_groups(touched: &[(String, Vec<String>)], root: &str) -> Vec<(String, Vec<PathBuf>)> {
    let mut listed: HashSet<String> = HashSet::new();
    let mut groups = Vec::new();
    for (title, touched_files) in touched {
        let files: Vec<PathBuf> = touched_files
            .iter()
            .filter(|path| inside(root, path))
            .map(PathBuf::from)
            .filter(|path| path.is_file() && office::upload_list::changed_since_upload(path))
            .filter(|path| listed.insert(normalize(&path.to_string_lossy())))
            .collect();
        if !files.is_empty() {
            groups.push((title.clone(), files));
        }
    }
    let Some(connection) = office::connection_for(root) else { return groups };
    let mut groups: Vec<(String, Vec<PathBuf>)> = groups
        .into_iter()
        .map(|(title, files)| (title, office::upload_list::without_kept_local(&connection, files)))
        .filter(|(_, files)| !files.is_empty())
        .collect();
    let queued: Vec<PathBuf> = office::upload_list::without_kept_local(&connection, office::upload_list::queued(&connection)).into_iter().filter(|path| listed.insert(normalize(&path.to_string_lossy()))).collect();
    if !queued.is_empty() {
        groups.push((QUEUED_TITLE.to_string(), queued));
    }
    groups
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inside_matches_folder_boundaries() {
        assert!(inside("F:/site", "F:\\site\\a.php"));
        assert!(!inside("F:/site", "F:/site2/a.php"));
        assert!(!inside("F:/site", "F:/site"));
    }
}
