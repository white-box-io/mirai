//! `mirai <folder or file>` from a terminal. The first Mirai queues the path here before its window opens; a
//! second `mirai <path>` while Mirai runs posts it to mirai-mcp's `/open`, which queues it here too. The window
//! takes the queue when it opens and each time the hub changes.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

static QUEUE: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

fn queue() -> MutexGuard<'static, Vec<PathBuf>> {
    QUEUE.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn push(path: PathBuf) {
    queue().push(path);
}

pub fn take() -> Vec<PathBuf> {
    std::mem::take(&mut *queue())
}

/// The folder or file a command-line argument names, made absolute against `base`.
/// None for a flag, an empty argument or a path that does not exist.
pub fn resolve(argument: &str, base: &Path) -> Option<PathBuf> {
    let argument = argument.trim().trim_matches('"');
    if argument.is_empty() || argument.starts_with('-') {
        return None;
    }
    let path = Path::new(argument);
    let joined = if path.is_absolute() { path.to_path_buf() } else { base.join(path) };
    let canonical = std::fs::canonicalize(&joined).ok()?;
    Some(without_verbatim_prefix(canonical))
}

/// `canonicalize` on Windows gives `\\?\C:\…`; Mirai stores plain `C:\…` folders.
fn without_verbatim_prefix(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{rest}"));
    }
    if let Some(rest) = text.strip_prefix(r"\\?\") {
        return PathBuf::from(rest);
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("mirai-open-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(folder.join("src")).unwrap();
        std::fs::write(folder.join("src").join("a.php"), "<?php").unwrap();
        folder
    }

    #[test]
    fn dot_is_the_base_folder() {
        let folder = scratch("dot");
        let resolved = resolve(".", &folder).unwrap();
        assert!(resolved.is_dir());
        assert!(!resolved.to_string_lossy().starts_with(r"\\?\"));
        assert_eq!(std::fs::canonicalize(&resolved).unwrap(), std::fs::canonicalize(&folder).unwrap());
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn relative_file_and_quotes_resolve() {
        let folder = scratch("file");
        assert!(resolve(r#""src\a.php""#, &folder).unwrap().is_file());
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn flags_and_missing_paths_are_none() {
        let folder = scratch("none");
        assert!(resolve("--help", &folder).is_none());
        assert!(resolve("", &folder).is_none());
        assert!(resolve("no-such-thing", &folder).is_none());
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn queue_hands_out_each_path_once() {
        push(PathBuf::from("x"));
        assert_eq!(take(), vec![PathBuf::from("x")]);
        assert!(take().is_empty());
    }
}
