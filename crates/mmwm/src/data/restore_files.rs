//! "Go back" in both windows: which files a restore point would put back, and which start picked. Files that you or
//! another thread changed start unpicked.

use agent::checkpoints::RestorePlan;

#[derive(Clone, Debug, PartialEq)]
pub struct RestoreFile {
    pub path: String,
    /// The file did not exist back then, so going back deletes it.
    pub deletes: bool,
    /// This thread changed it.
    pub by_thread: bool,
    pub picked: bool,
}

fn same_file(left: &str, right: &str) -> bool {
    let clean = |path: &str| path.replace('\\', "/").trim_start_matches("./").to_lowercase();
    let (left, right) = (clean(left), clean(right));
    left == right || left.ends_with(&format!("/{right}")) || right.ends_with(&format!("/{left}"))
}

/// The thread's own files first, then the rest, each by path. `touched` holds the paths the thread changed.
pub fn files_of(plan: RestorePlan, touched: &[String]) -> Vec<RestoreFile> {
    let file = |path: String, deletes: bool| {
        let by_thread = touched.iter().any(|touched| same_file(touched, &path));
        RestoreFile { path, deletes, by_thread, picked: by_thread }
    };
    let mut files: Vec<RestoreFile> = plan.changed.into_iter().map(|path| file(path, false)).collect();
    files.extend(plan.removed.into_iter().map(|path| file(path, true)));
    files.sort_by(|left, right| right.by_thread.cmp(&left.by_thread).then_with(|| left.path.cmp(&right.path)));
    files
}

/// The paths of the picked files.
pub fn picked_paths(files: &[RestoreFile]) -> Vec<String> {
    files.iter().filter(|file| file.picked).map(|file| file.path.clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn only_the_threads_own_files_start_picked() {
        let plan = RestorePlan { changed: vec!["src/a.rs".into(), "src/b.rs".into()], removed: vec!["src/new.rs".into()] };
        let files = files_of(plan, &["C:\\work\\src\\a.rs".into(), "src/new.rs".into()]);
        let seen: Vec<(&str, bool, bool)> = files.iter().map(|file| (file.path.as_str(), file.deletes, file.picked)).collect();
        assert_eq!(seen, [("src/a.rs", false, true), ("src/new.rs", true, true), ("src/b.rs", false, false)]);
        assert_eq!(picked_paths(&files), ["src/a.rs", "src/new.rs"]);
        assert!(!same_file("xa.rs", "a.rs"));
    }
}
