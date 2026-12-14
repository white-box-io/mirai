//! Safe saving and loading of small state files: writes never leave a half-written file,
//! and a file that cannot be read is moved aside instead of being overwritten.

use std::io::Write;
use std::path::{Path, PathBuf};

fn temp_path_for(path: &Path) -> PathBuf {
    let mut name = path.file_name().map(|name| name.to_os_string()).unwrap_or_default();
    name.push(".tmp");
    path.with_file_name(name)
}

fn write_and_sync(temp_path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut file = std::fs::File::create(temp_path)?;
    file.write_all(bytes)?;
    file.flush()?;
    file.sync_all()
}

/// Writes `bytes` to `<path>.tmp`, syncs it, then renames it over `path`. Creates the parent folder.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent().filter(|parent| !parent.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }
    let temp_path = temp_path_for(path);
    let result = write_and_sync(&temp_path, bytes).and_then(|()| std::fs::rename(&temp_path, path));
    if result.is_err() {
        let _ = std::fs::remove_file(&temp_path);
    }
    result
}

/// Moves a file that failed to parse aside as `<name>.damaged-<unix seconds>`. Returns the new path.
pub fn quarantine_damaged(path: &Path) -> Option<PathBuf> {
    let seconds = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_secs());
    let mut name = path.file_name().map(|name| name.to_os_string()).unwrap_or_default();
    name.push(format!(".damaged-{seconds}"));
    let damaged_path = path.with_file_name(name);
    std::fs::rename(path, &damaged_path).ok()?;
    Some(damaged_path)
}

/// Reads `path` and parses it. A missing file gives `None`. A file that fails to parse is quarantined, logged, and gives `None`.
pub fn read_or_quarantine<T>(path: &Path, parse: impl FnOnce(&str) -> Option<T>) -> Option<T> {
    let text = std::fs::read_to_string(path).ok()?;
    let parsed = parse(&text);
    if parsed.is_none() {
        match quarantine_damaged(path) {
            Some(damaged_path) => eprintln!("{} could not be read; kept as {}", path.display(), damaged_path.display()),
            None => eprintln!("{} could not be read", path.display()),
        }
    }
    parsed
}

#[cfg(test)]
mod tests {
    use super::{atomic_write, quarantine_damaged, read_or_quarantine};

    fn test_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("mirai-safe-file-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[::core::prelude::v1::test]
    fn atomic_write_creates_parent_and_replaces_content() {
        let dir = test_dir("write");
        let file = dir.join("nested").join("state.json");
        assert!(atomic_write(&file, b"one").is_ok());
        assert!(atomic_write(&file, b"two").is_ok());
        assert_eq!(std::fs::read_to_string(&file).unwrap_or_default(), "two");
        assert!(!dir.join("nested").join("state.json.tmp").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[::core::prelude::v1::test]
    fn quarantine_moves_file_aside() {
        let dir = test_dir("quarantine");
        let file = dir.join("state.json");
        assert!(atomic_write(&file, b"{broken").is_ok());
        let damaged = quarantine_damaged(&file);
        assert!(!file.exists());
        let damaged_exists = damaged.as_ref().is_some_and(|path| path.exists());
        assert!(damaged_exists);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[::core::prelude::v1::test]
    fn read_or_quarantine_moves_unparsable_file() {
        let dir = test_dir("read");
        let file = dir.join("state.json");
        assert!(atomic_write(&file, b"{broken").is_ok());
        let parsed: Option<serde_json::Value> = read_or_quarantine(&file, |text| serde_json::from_str(text).ok());
        assert!(parsed.is_none());
        assert!(!file.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[::core::prelude::v1::test]
    fn quarantine_missing_file_returns_none() {
        let dir = test_dir("missing");
        assert!(quarantine_damaged(&dir.join("none.json")).is_none());
    }
}
