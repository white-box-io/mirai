//! Outline of a project: files and their symbols, cached per project, rebuilt only for changed files.

use crate::repo_cache::{self, FileEntries, FileEntry};
use crate::symbols::{self, Language};
use crate::tokens::estimate;
use ignore::WalkBuilder;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

const MAX_FILE_BYTES: u64 = 300 * 1024;
const MAX_LINE_CHARS: usize = 2000;
const SKIPPED_FOLDERS: &[&str] = &["vendor", "node_modules", "target", "dist", "build", ".git"];
const RECENCY_WEIGHT: f64 = 30.0;

pub struct RepoMap {
    root: PathBuf,
    files: FileEntries,
}

impl RepoMap {
    /// Fresh scan, no cache used or written.
    pub fn scan(root: &Path) -> RepoMap {
        RepoMap { root: root.to_path_buf(), files: scan_files(root, &FileEntries::new()) }
    }

    /// Loads the cache, re-reads only changed files, saves the cache again.
    pub fn load_or_scan(root: &Path) -> RepoMap {
        let cache_path = repo_cache::cache_file(root);
        let files = scan_files(root, &repo_cache::load(&cache_path));
        repo_cache::save(&cache_path, &files);
        RepoMap { root: root.to_path_buf(), files }
    }

    /// Re-scans, keeping entries of unchanged files.
    pub fn refresh(&mut self) {
        self.files = scan_files(&self.root, &self.files);
    }

    pub fn files(&self) -> &FileEntries {
        &self.files
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Only the files whose path contains `needle` (case ignored, `\` and `/` alike). Empty needle keeps all.
    pub fn filtered(&self, needle: &str) -> RepoMap {
        let wanted = needle.trim().replace('\\', "/").to_lowercase();
        let files = self.files.iter().filter(|(path, _)| path.to_lowercase().contains(&wanted)).map(|(path, entry)| (path.clone(), entry.clone())).collect();
        RepoMap { root: self.root.clone(), files }
    }

    /// Compact outline: `path` then one indented line per symbol, best files first, cut to the token budget.
    pub fn render(&self, budget_tokens: usize) -> String {
        let mut used_tokens = 0;
        let mut chosen: Vec<(&str, String)> = Vec::new();
        for path in ranked_paths(&self.files) {
            let block = render_file(path, &self.files[path]);
            let cost = estimate(&block);
            if used_tokens + cost > budget_tokens {
                continue;
            }
            used_tokens += cost;
            chosen.push((path, block));
        }
        if chosen.is_empty() {
            return self.render_best_file_shrunk(budget_tokens);
        }
        chosen.sort_by(|first, second| first.0.cmp(second.0));
        chosen.into_iter().map(|(_, block)| block).collect()
    }

    fn render_best_file_shrunk(&self, budget_tokens: usize) -> String {
        let Some(best_path) = ranked_paths(&self.files).into_iter().next() else { return String::new() };
        let mut lines: Vec<String> = render_file(best_path, &self.files[best_path]).lines().map(String::from).collect();
        while lines.len() > 1 && estimate(&lines.join("\n")) > budget_tokens {
            lines.pop();
        }
        let shrunk = lines.join("\n");
        if estimate(&shrunk) > budget_tokens { String::new() } else { format!("{shrunk}\n") }
    }
}

fn render_file(path: &str, entry: &FileEntry) -> String {
    let mut block = format!("{path}\n");
    for symbol in &entry.symbols {
        block.push_str("  ");
        block.push_str(&symbol.render());
        block.push('\n');
    }
    block
}

/// Files with symbols, best first: many symbols and recently changed score high.
fn ranked_paths(files: &FileEntries) -> Vec<&str> {
    let oldest = files.values().map(|entry| entry.modified_millis).min().unwrap_or(0);
    let newest = files.values().map(|entry| entry.modified_millis).max().unwrap_or(0);
    let span = (newest - oldest).max(1) as f64;
    let score = |entry: &FileEntry| entry.symbols.len() as f64 + RECENCY_WEIGHT * (entry.modified_millis - oldest) as f64 / span;
    let mut scored: Vec<(&str, f64)> = files.iter().filter(|(_, entry)| !entry.symbols.is_empty()).map(|(path, entry)| (path.as_str(), score(entry))).collect();
    scored.sort_by(|first, second| second.1.total_cmp(&first.1).then(first.0.cmp(second.0)));
    scored.into_iter().map(|(path, _)| path).collect()
}

fn scan_files(root: &Path, previous: &FileEntries) -> FileEntries {
    let mut files = FileEntries::new();
    for found in walker(root).flatten() {
        let path = found.path();
        let Some(language) = supported_language(path) else { continue };
        let Ok(metadata) = found.metadata() else { continue };
        if !metadata.is_file() || metadata.len() > MAX_FILE_BYTES {
            continue;
        }
        let modified_millis = modified_millis(&metadata);
        let relative = relative_path(root, path);
        let unchanged = previous.get(&relative).filter(|old| old.modified_millis == modified_millis && old.size == metadata.len());
        let entry = match unchanged {
            Some(old) => old.clone(),
            None => FileEntry { modified_millis, size: metadata.len(), symbols: read_symbols(path, language) },
        };
        files.insert(relative, entry);
    }
    files
}

fn is_skipped_folder(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    SKIPPED_FOLDERS.contains(&lower.as_str()) || lower.starts_with("backup") || lower.ends_with("_backup") || lower.ends_with("-backup") || lower.ends_with(".bak") || lower == "old"
}

fn walker(root: &Path) -> ignore::Walk {
    WalkBuilder::new(root)
        .require_git(false)
        .filter_entry(|entry| !(entry.path().is_dir() && entry.file_name().to_str().is_some_and(is_skipped_folder)))
        .build()
}

fn supported_language(path: &Path) -> Option<Language> {
    let name = path.file_name()?.to_str()?;
    if name.contains(".min.") {
        return None;
    }
    Language::from_path(path)
}

fn read_symbols(path: &Path, language: Language) -> Vec<symbols::Symbol> {
    let Ok(text) = std::fs::read_to_string(path) else { return Vec::new() };
    if text.lines().any(|line| line.len() > MAX_LINE_CHARS) {
        return Vec::new();
    }
    symbols::extract(language, &text)
}

fn modified_millis(metadata: &std::fs::Metadata) -> u64 {
    metadata.modified().ok().and_then(|time| time.duration_since(UNIX_EPOCH).ok()).map_or(0, |elapsed| elapsed.as_millis() as u64)
}

fn relative_path(root: &Path, path: &Path) -> String {
    path.strip_prefix(root).unwrap_or(path).to_string_lossy().replace('\\', "/")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::symbols::{Symbol, SymbolKind};

    const PHP_SAMPLE: &str = "<?php\nclass Order {\n    public function total(array $items) {\n    }\n}\n";
    const JS_SAMPLE: &str = "export function render(node) {\n}\nconst LIMIT = 5;\n";

    fn sample_project() -> tempfile::TempDir {
        let folder = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(folder.path().join("src")).unwrap();
        std::fs::create_dir_all(folder.path().join("node_modules/pkg")).unwrap();
        std::fs::write(folder.path().join("src/Order.php"), PHP_SAMPLE).unwrap();
        std::fs::write(folder.path().join("src/view.js"), JS_SAMPLE).unwrap();
        std::fs::write(folder.path().join("src/view.min.js"), JS_SAMPLE).unwrap();
        std::fs::write(folder.path().join("node_modules/pkg/index.js"), JS_SAMPLE).unwrap();
        std::fs::create_dir_all(folder.path().join("Backup/2026-07-07")).unwrap();
        std::fs::write(folder.path().join("Backup/2026-07-07/Order.php"), PHP_SAMPLE).unwrap();
        std::fs::write(folder.path().join("notes.txt"), "function nope() {}").unwrap();
        folder
    }

    #[test]
    fn load_or_scan_writes_the_cache_file() {
        let project = sample_project();
        let cache_path = repo_cache::cache_file(project.path());
        let map = RepoMap::load_or_scan(project.path());
        let written = cache_path.is_file();
        let reloaded = repo_cache::load(&cache_path);
        if let Some(folder) = cache_path.parent() {
            let _ = std::fs::remove_dir_all(folder);
        }
        assert!(written, "no cache at {}", cache_path.display());
        assert_eq!(reloaded.len(), map.files().len());
    }

    #[test]
    fn load_or_scan_drops_cached_files_that_are_no_longer_walked() {
        let project = sample_project();
        let cache_path = repo_cache::cache_file(project.path());
        let mut stale = RepoMap::scan(project.path()).files().clone();
        let old_entry = stale["src/Order.php"].clone();
        stale.insert("Backup/2026-07-07/Order.php".into(), old_entry);
        stale.insert("gone/deleted.php".into(), stale["src/Order.php"].clone());
        repo_cache::save(&cache_path, &stale);
        let map = RepoMap::load_or_scan(project.path());
        let saved = repo_cache::load(&cache_path);
        if let Some(folder) = cache_path.parent() {
            let _ = std::fs::remove_dir_all(folder);
        }
        let expected = vec!["src/Order.php", "src/view.js"];
        assert_eq!(map.files().keys().collect::<Vec<_>>(), expected);
        assert_eq!(saved.keys().collect::<Vec<_>>(), expected);
    }

    #[test]
    fn scan_lists_php_and_js_and_skips_the_rest() {
        let project = sample_project();
        let map = RepoMap::scan(project.path());
        let paths: Vec<&String> = map.files().keys().collect();
        assert_eq!(paths, vec!["src/Order.php", "src/view.js"]);
    }

    #[test]
    fn render_has_compact_outline() {
        let project = sample_project();
        let outline = RepoMap::scan(project.path()).render(1000);
        let expected = "src/Order.php\n  class Order :2\n  method total(array $items) :3\nsrc/view.js\n  fn render(node) :1\n  const LIMIT :3\n";
        assert_eq!(outline, expected);
    }

    #[test]
    fn render_respects_budget() {
        let project = sample_project();
        let map = RepoMap::scan(project.path());
        let outline = map.render(15);
        assert!(estimate(&outline) <= 15);
        assert!(!outline.is_empty());
        assert!(outline.len() < map.render(1000).len());
    }

    #[test]
    fn unchanged_files_keep_cached_symbols() {
        let project = sample_project();
        let mut map = RepoMap::scan(project.path());
        let fake = Symbol { kind: SymbolKind::Function, name: "fromCache".into(), args: String::new(), line: 1, end_line: 1 };
        map.files.get_mut("src/view.js").unwrap().symbols = vec![fake.clone()];
        map.refresh();
        assert_eq!(map.files()["src/view.js"].symbols, vec![fake]);
        assert_eq!(map.files()["src/Order.php"].symbols.len(), 2);
    }

    #[test]
    fn changed_files_are_re_read() {
        let project = sample_project();
        let mut map = RepoMap::scan(project.path());
        std::fs::write(project.path().join("src/view.js"), "function brandNew() {}\nfunction another() {}\n").unwrap();
        map.refresh();
        let names: Vec<&str> = map.files()["src/view.js"].symbols.iter().map(|symbol| symbol.name.as_str()).collect();
        assert_eq!(names, vec!["brandNew", "another"]);
    }

    #[test]
    fn oversized_files_are_skipped() {
        let project = sample_project();
        let big = "function x() {}\n".repeat(30_000);
        std::fs::write(project.path().join("src/big.js"), big).unwrap();
        assert!(!RepoMap::scan(project.path()).files().contains_key("src/big.js"));
    }
}
