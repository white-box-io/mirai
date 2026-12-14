//! The agent that last started editing each file, for a short time.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Entries older than this are dropped when a new edit is recorded.
const KEEP_FOR: Duration = Duration::from_secs(60);

struct LiveEdit {
    agent: String,
    at: Instant,
}

fn edits() -> &'static Mutex<HashMap<String, LiveEdit>> {
    static EDITS: OnceLock<Mutex<HashMap<String, LiveEdit>>> = OnceLock::new();
    EDITS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Same key for `C:\a\b.rs` and `c:/a/b.rs`.
fn key(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/").to_lowercase()
}

/// Notes that `agent` is editing `path` now.
pub fn record(path: &Path, agent: &str) {
    let Ok(mut map) = edits().lock() else { return };
    map.retain(|_, edit| edit.at.elapsed() < KEEP_FOR);
    map.insert(key(path), LiveEdit { agent: agent.to_string(), at: Instant::now() });
}

/// The agent that edited `path` within `within`, if any.
pub fn editor_within(path: &Path, within: Duration) -> Option<String> {
    let map = edits().lock().ok()?;
    let edit = map.get(&key(path))?;
    (edit.at.elapsed() < within).then(|| edit.agent.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recorded_edit_names_its_agent() {
        record(Path::new("C:\\work\\lib.rs"), "Codex worker");
        assert_eq!(editor_within(Path::new("c:/work/lib.rs"), Duration::from_secs(10)).as_deref(), Some("Codex worker"));
    }

    #[test]
    fn unknown_file_has_no_editor() {
        assert_eq!(editor_within(Path::new("C:/nothing/here.rs"), Duration::from_secs(10)), None);
    }
}
