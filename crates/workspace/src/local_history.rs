//! Local history: a copy of a file under ~/.mirai/history/<project hash>/<relative path>/<millis>.<ext> after each save.
//! Files over 2 MB and non-text files are skipped. Versions older than 7 days, and all beyond the newest 50, are pruned.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;
const MAX_VERSIONS: usize = 50;
const KEEP_DAYS: u64 = 7;

#[derive(Clone)]
pub(crate) struct HistoryVersion {
    pub(crate) file: PathBuf,
    pub(crate) saved_at_millis: u64,
    pub(crate) bytes: u64,
}

fn fnv_hash(text: &str) -> String {
    let hash = text.bytes().fold(0xcbf29ce484222325u64, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3));
    format!("{hash:016x}")
}

fn now_millis() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|elapsed| elapsed.as_millis() as u64).unwrap_or(0)
}

/// The folder holding every version of one file.
pub(crate) fn history_dir(project_root: &Path, file: &Path) -> PathBuf {
    let project_dir = paths::mirai_dir().join("history").join(fnv_hash(&project_root.to_string_lossy()));
    match file.strip_prefix(project_root) {
        Ok(relative) => project_dir.join(relative),
        Err(_) => project_dir.join("_outside").join(fnv_hash(&file.to_string_lossy())).join(file.file_name().unwrap_or_default()),
    }
}

fn version_file_name(file: &Path, millis: u64) -> String {
    match file.extension() {
        Some(extension) => format!("{millis}.{}", extension.to_string_lossy()),
        None => millis.to_string(),
    }
}

fn millis_of(version_file: &Path) -> Option<u64> {
    version_file.file_stem()?.to_str()?.parse().ok()
}

/// Newest first.
pub(crate) fn list_versions(project_root: &Path, file: &Path) -> Vec<HistoryVersion> {
    let Ok(entries) = std::fs::read_dir(history_dir(project_root, file)) else { return Vec::new() };
    let mut versions: Vec<HistoryVersion> = entries
        .flatten()
        .filter_map(|entry| {
            let metadata = entry.metadata().ok().filter(|metadata| metadata.is_file())?;
            Some(HistoryVersion { saved_at_millis: millis_of(&entry.path())?, file: entry.path(), bytes: metadata.len() })
        })
        .collect();
    versions.sort_by(|a, b| b.saved_at_millis.cmp(&a.saved_at_millis));
    versions
}

/// Copies the saved file into history. Meant to run off the UI thread.
pub(crate) fn record_version(project_root: &Path, file: &Path) {
    let Ok(metadata) = std::fs::metadata(file) else { return };
    if metadata.len() > MAX_FILE_BYTES {
        return;
    }
    let Ok(bytes) = std::fs::read(file) else { return };
    if std::str::from_utf8(&bytes).is_err() {
        return;
    }
    let versions = list_versions(project_root, file);
    if versions.first().and_then(|newest| std::fs::read(&newest.file).ok()).is_some_and(|newest| newest == bytes) {
        return;
    }
    let folder = history_dir(project_root, file);
    if std::fs::create_dir_all(&folder).is_err() {
        return;
    }
    let _ = std::fs::write(folder.join(version_file_name(file, now_millis())), &bytes);
    prune(project_root, file);
}

fn prune(project_root: &Path, file: &Path) {
    let oldest_kept = now_millis().saturating_sub(Duration::from_secs(KEEP_DAYS * 24 * 60 * 60).as_millis() as u64);
    for (position, version) in list_versions(project_root, file).into_iter().enumerate() {
        if position >= MAX_VERSIONS || version.saved_at_millis < oldest_kept {
            let _ = std::fs::remove_file(&version.file);
        }
    }
}

pub(crate) fn read_version(version: &HistoryVersion) -> Option<String> {
    std::fs::read_to_string(&version.file).ok()
}
