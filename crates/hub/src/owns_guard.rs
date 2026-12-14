//! Guard against two parallel tasks owning overlapping paths in the same cwd.
//!
//! Call `overlapping_owner` before starting a new task.  It returns the first
//! listed thread whose `owns` list clashes with the new task's `owns` list,
//! or `None` when the start is safe.

/// One snapshot of a thread, enough to check for path overlap.
pub struct RunningThread<'a> {
    pub thread_id: &'a str,
    pub cwd: &'a str,
    pub owns: &'a [String],
}

/// Returns `(thread_id, conflicting_path)` if any listed thread in the same
/// cwd owns a path that overlaps with `new_owns`.
///
/// Two paths *overlap* when they are equal, or one is an ancestor folder of
/// the other. Paths are normalised first (see `normalise`); relative paths
/// are resolved against the project root (the cwd).
///
/// An empty `new_owns` slice always returns `None` (no check requested).
pub fn overlapping_owner<'a>(
    new_owns: &[String],
    running: &[RunningThread<'a>],
    cwd: &str,
) -> Option<(&'a str, String)> {
    if new_owns.is_empty() {
        return None;
    }
    let root = normalise(cwd, "");
    for thread in running {
        if normalise(thread.cwd, "") != root {
            continue;
        }
        let existing_paths: Vec<String> = thread.owns.iter().map(|path| normalise(path, &root)).collect();
        for new_path in new_owns {
            let normalised_new = normalise(new_path, &root);
            if existing_paths.iter().any(|existing| paths_overlap(&normalised_new, existing)) {
                return Some((thread.thread_id, new_path.clone()));
            }
        }
    }
    None
}

/// Canonical-ish form: forward slashes, no `.` parts, `..` resolved, no trailing slash,
/// lowercase on Windows, relative paths joined to `root` (already normalised).
fn normalise(path: &str, root: &str) -> String {
    let mut text = path.trim().replace('\\', "/");
    if cfg!(windows) {
        text = text.to_lowercase();
    }
    let is_absolute = text.starts_with('/') || text.as_bytes().get(1) == Some(&b':');
    if !is_absolute && !root.is_empty() {
        text = format!("{root}/{text}");
    }
    let mut parts: Vec<&str> = Vec::new();
    for part in text.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if parts.last().is_some_and(|last| *last != "..") {
                    parts.pop();
                } else {
                    parts.push(part);
                }
            }
            other => parts.push(other),
        }
    }
    let joined = parts.join("/");
    if text.starts_with('/') { format!("/{joined}") } else { joined }
}

/// True when the two normalised paths are equal, or one is a folder prefix of
/// the other (i.e. `a` starts with `b/` or `b` starts with `a/`).
fn paths_overlap(a: &str, b: &str) -> bool {
    a == b || a.starts_with(&format!("{b}/")) || b.starts_with(&format!("{a}/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn thread<'a>(id: &'a str, cwd: &'a str, owns: &'a [String]) -> RunningThread<'a> {
        RunningThread { thread_id: id, cwd, owns }
    }

    #[::core::prelude::v1::test]
    fn no_owns_always_ok() {
        let owns = ["C:\\proj\\src".to_string()];
        let running = [thread("t1", "C:\\proj", &owns)];
        assert!(overlapping_owner(&[], &running, "C:\\proj").is_none());
    }

    #[::core::prelude::v1::test]
    fn exact_match_conflicts() {
        let existing = vec!["C:\\proj\\src\\foo.rs".to_string()];
        let running = [thread("t1", "C:\\proj", &existing)];
        let new_owns = vec!["C:\\proj\\src\\foo.rs".to_string()];
        let result = overlapping_owner(&new_owns, &running, "C:\\proj");
        assert_eq!(result, Some(("t1", "C:\\proj\\src\\foo.rs".to_string())));
    }

    #[::core::prelude::v1::test]
    fn folder_prefix_conflicts() {
        let existing = vec!["C:\\proj\\src".to_string()];
        let running = [thread("t1", "C:\\proj", &existing)];
        let new_owns = vec!["C:\\proj\\src\\lib.rs".to_string()];
        assert!(overlapping_owner(&new_owns, &running, "C:\\proj").is_some());
    }

    #[::core::prelude::v1::test]
    fn parent_folder_conflicts() {
        let existing = vec!["C:\\proj\\src\\lib.rs".to_string()];
        let running = [thread("t1", "C:\\proj", &existing)];
        let new_owns = vec!["C:\\proj\\src".to_string()];
        assert!(overlapping_owner(&new_owns, &running, "C:\\proj").is_some());
    }

    #[::core::prelude::v1::test]
    fn different_cwd_no_conflict() {
        let existing = vec!["C:\\proj\\src\\foo.rs".to_string()];
        let running = [thread("t1", "C:\\other", &existing)];
        let new_owns = vec!["C:\\proj\\src\\foo.rs".to_string()];
        assert!(overlapping_owner(&new_owns, &running, "C:\\proj").is_none());
    }

    #[::core::prelude::v1::test]
    fn different_files_no_conflict() {
        let existing = vec!["C:\\proj\\src\\a.rs".to_string()];
        let running = [thread("t1", "C:\\proj", &existing)];
        let new_owns = vec!["C:\\proj\\src\\b.rs".to_string()];
        assert!(overlapping_owner(&new_owns, &running, "C:\\proj").is_none());
    }

    #[::core::prelude::v1::test]
    fn forward_slashes_normalised() {
        let existing = vec!["C:/proj/src/foo.rs".to_string()];
        let running = [thread("t1", "C:/proj", &existing)];
        let new_owns = vec!["C:\\proj\\src\\foo.rs".to_string()];
        assert!(overlapping_owner(&new_owns, &running, "C:\\proj").is_some());
    }

    #[cfg(windows)]
    #[::core::prelude::v1::test]
    fn case_insensitive_on_windows() {
        let existing = vec!["C:\\Proj\\Src\\Foo.rs".to_string()];
        let running = [thread("t1", "C:\\proj", &existing)];
        let new_owns = vec!["c:\\proj\\src\\foo.rs".to_string()];
        assert!(overlapping_owner(&new_owns, &running, "C:\\proj").is_some());
    }

    #[::core::prelude::v1::test]
    fn sibling_folder_no_conflict() {
        let existing = vec!["C:\\proj\\src\\a".to_string()];
        let running = [thread("t1", "C:\\proj", &existing)];
        let new_owns = vec!["C:\\proj\\src\\ab".to_string()];
        assert!(overlapping_owner(&new_owns, &running, "C:\\proj").is_none());
    }

    #[::core::prelude::v1::test]
    fn dot_slash_and_relative_paths_resolve_against_cwd() {
        let existing = vec!["./src/foo.rs".to_string()];
        let running = [thread("t1", "C:\\proj", &existing)];
        let new_owns = vec!["C:\\proj\\src\\foo.rs".to_string()];
        assert!(overlapping_owner(&new_owns, &running, "C:\\proj").is_some());
    }

    #[::core::prelude::v1::test]
    fn dot_dot_is_resolved() {
        let existing = vec!["C:/proj/src/../lib/a.rs".to_string()];
        let running = [thread("t1", "C:/proj", &existing)];
        let new_owns = vec!["lib".to_string()];
        assert!(overlapping_owner(&new_owns, &running, "C:/proj").is_some());
    }

    #[::core::prelude::v1::test]
    fn trailing_slash_folder_owns_children() {
        let existing = vec!["src/".to_string()];
        let running = [thread("t1", "C:/proj", &existing)];
        let new_owns = vec!["src/deep/x.rs".to_string()];
        assert!(overlapping_owner(&new_owns, &running, "C:/proj").is_some());
    }
}
