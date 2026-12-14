//! Answer cache: a read-only question asked again with the same files gets the saved answer.
//! The key covers the prompt, the model and the content of every attached file, so any change is a miss.
//! Files the agent read on its own are saved with the answer and checked again before it is reused.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const MAX_ENTRIES: usize = 200;

/// Tool kinds that depend on nothing outside the files we can check. Search and fetch see things we cannot
/// stamp (other files, the web), and edit, execute, move, delete and other can write.
const CACHEABLE_TOOL_KINDS: &[&str] = &["read", "think"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileStamp {
    pub path: String,
    pub hash: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CachedAnswer {
    pub key: String,
    pub answer: String,
    pub saved_at: u64,
    /// Files the agent read to answer; the answer is reused only while they are unchanged.
    #[serde(default)]
    pub read_files: Vec<FileStamp>,
}

pub fn cache_file() -> PathBuf {
    paths::mirai_dir().join("answer_cache.json")
}

/// A turn may be cached only when it changed no file and every tool it used only reads.
pub fn is_cacheable(tool_kinds: &[&str], changed_files: bool) -> bool {
    !changed_files && tool_kinds.iter().all(|kind| CACHEABLE_TOOL_KINDS.contains(kind))
}

pub fn content_hash(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325, |hash, byte| (hash ^ u64::from(*byte)).wrapping_mul(0x100000001b3))
}

/// Hash of the prompt (mentions already expanded), the model and each attached file's content, in order of path.
pub fn answer_key(prompt: &str, model: &str, file_contents: &[(String, Vec<u8>)]) -> String {
    let mut files: Vec<(&String, u64)> = file_contents.iter().map(|(path, bytes)| (path, content_hash(bytes))).collect();
    files.sort();
    let mut parts = vec![prompt.to_string(), model.to_string()];
    parts.extend(files.into_iter().map(|(path, hash)| format!("{path}={hash:016x}")));
    format!("{:016x}", content_hash(parts.join("\u{1f}").as_bytes()))
}

/// "Read src/a.rs" or "Read `src/a.rs`" -> "src/a.rs": the last word, when it looks like a path.
pub fn read_path_from_title(title: &str) -> Option<&str> {
    let last_word = title.trim().rsplit_once(' ')?.1.trim_matches(['`', '"', '\'']);
    let looks_like_path = last_word.contains('/') || last_word.contains('\\') || last_word.contains('.');
    looks_like_path.then_some(last_word)
}

/// Content hashes of the given files (relative paths are taken from `cwd`). None when any cannot be read.
pub fn stamp_files(cwd: &Path, paths: &[String]) -> Option<Vec<FileStamp>> {
    paths
        .iter()
        .map(|path| {
            let bytes = std::fs::read(cwd.join(path)).ok()?;
            Some(FileStamp { path: path.clone(), hash: content_hash(&bytes) })
        })
        .collect()
}

pub fn stamps_unchanged(cwd: &Path, stamps: &[FileStamp]) -> bool {
    stamps.iter().all(|stamp| std::fs::read(cwd.join(&stamp.path)).is_ok_and(|bytes| content_hash(&bytes) == stamp.hash))
}

/// What was last read from or written to one cache file, and the file time it matches.
struct CachedFile {
    modified: Option<std::time::SystemTime>,
    entries: Vec<CachedAnswer>,
}

static MEMORY: std::sync::Mutex<Option<std::collections::HashMap<PathBuf, CachedFile>>> = std::sync::Mutex::new(None);

fn lock_memory() -> std::sync::MutexGuard<'static, Option<std::collections::HashMap<PathBuf, CachedFile>>> {
    MEMORY.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn file_time(path: &Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(path).and_then(|meta| meta.modified()).ok()
}

/// An unparsable cache file is kept as `<name>.corrupt-<unix seconds>` instead of being overwritten.
fn quarantine_corrupt_file(path: &Path) {
    let seconds = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_secs());
    let mut name = path.file_name().map(|name| name.to_os_string()).unwrap_or_default();
    name.push(format!(".corrupt-{seconds}"));
    let _ = std::fs::rename(path, path.with_file_name(name));
}

fn read_entries(cache_path: &Path) -> Vec<CachedAnswer> {
    let Ok(text) = std::fs::read_to_string(cache_path) else { return Vec::new() };
    serde_json::from_str(&text).unwrap_or_else(|_| {
        quarantine_corrupt_file(cache_path);
        Vec::new()
    })
}

/// The in-memory entries of the file, read again only when the file's modified time changed.
fn current_file<'a>(memory: &'a mut std::collections::HashMap<PathBuf, CachedFile>, cache_path: &Path) -> &'a mut CachedFile {
    let modified = file_time(cache_path);
    let is_stale = memory.get(cache_path).is_none_or(|cached| cached.modified != modified);
    if is_stale {
        let entries = read_entries(cache_path);
        memory.insert(cache_path.to_path_buf(), CachedFile { modified: file_time(cache_path), entries });
    }
    memory.get_mut(cache_path).expect("inserted above")
}

/// Writes through a temporary file, so a crash never leaves half a cache. True when the file was replaced.
fn save(cache_path: &Path, entries: &[CachedAnswer]) -> bool {
    let Some(folder) = cache_path.parent() else { return false };
    if std::fs::create_dir_all(folder).is_err() {
        return false;
    }
    let Ok(text) = serde_json::to_string(entries) else { return false };
    let temporary = cache_path.with_extension("json.tmp");
    std::fs::write(&temporary, text).is_ok() && std::fs::rename(&temporary, cache_path).is_ok()
}

pub fn load(cache_path: &Path) -> Vec<CachedAnswer> {
    let mut guard = lock_memory();
    current_file(guard.get_or_insert_with(Default::default), cache_path).entries.clone()
}

pub fn lookup_in(cache_path: &Path, key: &str) -> Option<CachedAnswer> {
    let mut guard = lock_memory();
    current_file(guard.get_or_insert_with(Default::default), cache_path).entries.iter().find(|entry| entry.key == key).cloned()
}

/// Adds or replaces the entry for its key; keeps only the newest `MAX_ENTRIES`.
pub fn store_in(cache_path: &Path, entry: CachedAnswer) {
    let mut guard = lock_memory();
    let cached = current_file(guard.get_or_insert_with(Default::default), cache_path);
    cached.entries.retain(|existing| existing.key != entry.key);
    cached.entries.push(entry);
    let surplus = cached.entries.len().saturating_sub(MAX_ENTRIES);
    cached.entries.drain(..surplus);
    if save(cache_path, &cached.entries) {
        cached.modified = file_time(cache_path);
    }
}

pub fn lookup(key: &str) -> Option<CachedAnswer> {
    lookup_in(&cache_file(), key)
}

pub fn store(entry: CachedAnswer) {
    store_in(&cache_file(), entry);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &str, text: &str) -> (String, Vec<u8>) {
        (path.to_string(), text.as_bytes().to_vec())
    }

    fn entry(key: &str, answer: &str, saved_at: u64) -> CachedAnswer {
        CachedAnswer { key: key.into(), answer: answer.into(), saved_at, read_files: Vec::new() }
    }

    #[test]
    fn same_input_gives_same_key() {
        let files = [file("a.rs", "fn a() {}")];
        assert_eq!(answer_key("explain", "m1", &files), answer_key("explain", "m1", &files));
    }

    #[test]
    fn file_order_does_not_matter() {
        let first = [file("a.rs", "1"), file("b.rs", "2")];
        let second = [file("b.rs", "2"), file("a.rs", "1")];
        assert_eq!(answer_key("p", "m", &first), answer_key("p", "m", &second));
    }

    #[test]
    fn changed_file_prompt_or_model_is_a_miss() {
        let base = answer_key("explain", "m1", &[file("a.rs", "old")]);
        assert_ne!(base, answer_key("explain", "m1", &[file("a.rs", "new")]));
        assert_ne!(base, answer_key("explain!", "m1", &[file("a.rs", "old")]));
        assert_ne!(base, answer_key("explain", "m2", &[file("a.rs", "old")]));
        assert_ne!(base, answer_key("explain", "m1", &[file("a.rs", "old"), file("b.rs", "x")]));
    }

    #[test]
    fn only_read_and_think_turns_are_cacheable() {
        assert!(is_cacheable(&[], false));
        assert!(is_cacheable(&["read", "think"], false));
        assert!(!is_cacheable(&["read", "edit"], false));
        assert!(!is_cacheable(&["execute"], false));
        assert!(!is_cacheable(&["search"], false));
        assert!(!is_cacheable(&["fetch"], false));
        assert!(!is_cacheable(&["other"], false));
        assert!(!is_cacheable(&["read"], true));
    }

    #[test]
    fn read_path_comes_from_the_title() {
        assert_eq!(read_path_from_title("Read src/a.rs"), Some("src/a.rs"));
        assert_eq!(read_path_from_title("Read `src\\a.rs`"), Some("src\\a.rs"));
        assert_eq!(read_path_from_title("Read File"), None);
        assert_eq!(read_path_from_title("Read"), None);
    }

    #[test]
    fn read_files_are_checked_before_reuse() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("a.rs"), "one").unwrap();
        let stamps = stamp_files(folder.path(), &["a.rs".to_string()]).unwrap();
        assert!(stamps_unchanged(folder.path(), &stamps));
        std::fs::write(folder.path().join("a.rs"), "two").unwrap();
        assert!(!stamps_unchanged(folder.path(), &stamps));
        std::fs::remove_file(folder.path().join("a.rs")).unwrap();
        assert!(!stamps_unchanged(folder.path(), &stamps));
        assert_eq!(stamp_files(folder.path(), &["missing.rs".to_string()]), None);
    }

    #[test]
    fn store_then_lookup_and_replace() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("answer_cache.json");
        assert_eq!(lookup_in(&path, "k1"), None);
        store_in(&path, entry("k1", "first", 10));
        store_in(&path, entry("k1", "second", 20));
        let found = lookup_in(&path, "k1").unwrap();
        assert_eq!((found.answer.as_str(), found.saved_at), ("second", 20));
        assert_eq!(load(&path).len(), 1);
    }

    #[test]
    fn a_corrupt_cache_file_is_kept_aside_not_overwritten() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("answer_cache.json");
        std::fs::write(&path, "{ broken").unwrap();
        assert_eq!(lookup_in(&path, "k1"), None);
        store_in(&path, entry("k1", "fresh", 1));
        let kept_aside = std::fs::read_dir(folder.path()).unwrap().flatten().filter(|file| file.file_name().to_string_lossy().starts_with("answer_cache.json.corrupt-")).count();
        assert_eq!(kept_aside, 1);
        assert_eq!(lookup_in(&path, "k1").unwrap().answer, "fresh");
    }

    #[test]
    fn an_outside_change_to_the_file_is_picked_up() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("answer_cache.json");
        store_in(&path, entry("k1", "first", 1));
        std::fs::write(&path, "[]").unwrap();
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
        std::fs::File::options().write(true).open(&path).unwrap().set_modified(later).unwrap();
        assert_eq!(lookup_in(&path, "k1"), None);
    }

    #[test]
    fn keeps_only_the_newest_entries() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("answer_cache.json");
        for number in 0..MAX_ENTRIES + 5 {
            store_in(&path, entry(&format!("k{number}"), "a", number as u64));
        }
        assert_eq!(load(&path).len(), MAX_ENTRIES);
        assert_eq!(lookup_in(&path, "k0"), None);
        assert!(lookup_in(&path, &format!("k{}", MAX_ENTRIES + 4)).is_some());
    }
}
