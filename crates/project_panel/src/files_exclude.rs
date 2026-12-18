//! Settings → Files: patterns (like `**/node_modules`, `*.log`) hidden from the file tree and the file finder.

use ignore::gitignore::{Gitignore, GitignoreBuilder};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

static PATTERNS: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// The matcher built for the last project folder and the patterns it was built from.
static MATCHER: Mutex<Option<(PathBuf, Vec<String>, Arc<Gitignore>)>> = Mutex::new(None);

pub fn set_files_exclude(patterns: Vec<String>) {
    *PATTERNS.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = patterns;
}

pub fn files_exclude() -> Vec<String> {
    PATTERNS.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
}

fn build_matcher(root: &Path, patterns: &[String]) -> Gitignore {
    let mut builder = GitignoreBuilder::new(root);
    for pattern in patterns {
        let _ = builder.add_line(None, pattern.trim());
    }
    builder.build().unwrap_or_else(|_| Gitignore::empty())
}

fn matcher_for(root: &Path, patterns: &[String]) -> Arc<Gitignore> {
    let mut cached = MATCHER.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some((cached_root, cached_patterns, matcher)) = cached.as_ref()
        && cached_root == root
        && cached_patterns == patterns
    {
        return matcher.clone();
    }
    let matcher = Arc::new(build_matcher(root, patterns));
    *cached = Some((root.to_path_buf(), patterns.to_vec(), matcher.clone()));
    matcher
}

#[derive(Clone)]
pub struct ExcludeSnapshot {
    matcher: Option<Arc<Gitignore>>,
}

impl ExcludeSnapshot {
    /// Reads the pattern list and builds (or reuses) its matcher once for a tree or file walk.
    pub fn for_root(root: &Path) -> Self {
        let patterns = files_exclude();
        let matcher = (!patterns.is_empty()).then(|| matcher_for(root, &patterns));
        Self { matcher }
    }

    pub fn is_excluded(&self, path: &Path, is_dir: bool) -> bool {
        self.matcher.as_ref().is_some_and(|matcher| matcher.matched_path_or_any_parents(path, is_dir).is_ignore())
    }
}

/// True when `path` (inside `root`) matches one of the exclude patterns, or sits inside a folder that does.
pub fn is_excluded(root: &Path, path: &Path, is_dir: bool) -> bool {
    ExcludeSnapshot::for_root(root).is_excluded(path, is_dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn matches(patterns: &[&str], root: &str, path: &str, is_dir: bool) -> bool {
        let patterns: Vec<String> = patterns.iter().map(|pattern| pattern.to_string()).collect();
        build_matcher(Path::new(root), &patterns).matched_path_or_any_parents(Path::new(path), is_dir).is_ignore()
    }

    #[::core::prelude::v1::test]
    fn folder_and_extension_patterns_match() {
        assert!(matches(&["**/node_modules"], "/p", "/p/web/node_modules", true));
        assert!(matches(&["*.log"], "/p", "/p/a/b.log", false));
        assert!(!matches(&["*.log"], "/p", "/p/a/b.rs", false));
    }

    #[::core::prelude::v1::test]
    fn a_file_inside_an_excluded_folder_is_excluded() {
        assert!(matches(&["dist"], "/p", "/p/dist/app.js", false));
    }

    #[::core::prelude::v1::test]
    fn no_patterns_exclude_nothing() {
        assert!(!matches(&[], "/p", "/p/a.rs", false));
    }
}
