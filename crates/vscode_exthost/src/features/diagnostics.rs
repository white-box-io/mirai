//! Problems extensions report (`languages.createDiagnosticCollection`): MainThreadDiagnostics `$changeMany(owner,
//! [[uri, markers | undefined], ...])` and `$clear(owner)`. Kept per file path for the editor to show, with a revision
//! that goes up on every change so the editor knows when to look again.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::Value;

/// One problem, zero-based lines and UTF-16 columns.
#[derive(Debug, Clone, PartialEq)]
pub struct HostDiagnostic {
    pub start_line: u32,
    pub start_character: u32,
    pub end_line: u32,
    pub end_character: u32,
    /// 1 error, 2 warning, 3 information, 4 hint (LSP numbers).
    pub severity: u8,
    pub message: String,
    pub source: Option<String>,
    pub code: Option<String>,
}

#[derive(Default)]
struct Store {
    /// owner -> file key -> problems.
    owners: HashMap<String, HashMap<String, Vec<HostDiagnostic>>>,
    /// file key -> the revision of its last change, so the editor redraws only files that changed.
    changed_at: HashMap<String, u64>,
}

static STORE: Mutex<Option<Store>> = Mutex::new(None);
static REVISION: AtomicU64 = AtomicU64::new(0);

/// The key a file is stored under: its path, lowercased on Windows, with forward slashes.
pub fn path_key(path: &str) -> String {
    let path = path.replace('\\', "/");
    let path = path.strip_prefix('/').filter(|rest| rest.as_bytes().get(1) == Some(&b':')).unwrap_or(&path);
    if cfg!(windows) { path.to_lowercase() } else { path.to_owned() }
}

/// Goes up on every change; 0 when nothing was ever reported.
pub fn revision() -> u64 {
    REVISION.load(Ordering::SeqCst)
}

/// Every extension's problems for the file at `path`.
pub fn for_path(path: &str) -> Vec<HostDiagnostic> {
    let key = path_key(path);
    let store = STORE.lock().unwrap();
    store.as_ref().map(|store| store.owners.values().filter_map(|files| files.get(&key)).flatten().cloned().collect()).unwrap_or_default()
}

/// The revision at which the problems of `path` last changed; 0 when never.
pub fn revision_for(path: &str) -> u64 {
    let store = STORE.lock().unwrap();
    store.as_ref().and_then(|store| store.changed_at.get(&path_key(path)).copied()).unwrap_or(0)
}

/// Drops everything (the host restarted).
pub fn clear_all() {
    let revision = REVISION.fetch_add(1, Ordering::SeqCst) + 1;
    let mut store = STORE.lock().unwrap();
    if let Some(store) = store.as_mut() {
        store.owners.clear();
        store.changed_at.values_mut().for_each(|changed| *changed = revision);
    }
}

/// Takes `$changeMany` or `$clear` from the host.
pub fn apply(method: &str, args: &[Value]) {
    let owner = args.first().and_then(Value::as_str).unwrap_or_default().to_owned();
    let mut store = STORE.lock().unwrap();
    let store = store.get_or_insert_with(Store::default);
    let revision = REVISION.load(Ordering::SeqCst) + 1;
    let mut touched: Vec<String> = Vec::new();
    match method {
        "$clear" => {
            if let Some(files) = store.owners.remove(&owner) {
                touched.extend(files.into_keys());
            }
        }
        "$changeMany" => {
            let files = store.owners.entry(owner).or_default();
            for entry in args.get(1).and_then(Value::as_array).into_iter().flatten() {
                let Some(path) = entry[0]["path"].as_str() else { continue };
                if entry[0]["scheme"].as_str().is_some_and(|scheme| scheme != "file") {
                    continue;
                }
                let key = path_key(path);
                touched.push(key.clone());
                match entry[1].as_array() {
                    Some(markers) => {
                        files.insert(key, markers.iter().map(parse_marker).collect());
                    }
                    None => {
                        files.remove(&key);
                    }
                }
            }
        }
        _ => return,
    }
    for key in touched {
        store.changed_at.insert(key, revision);
    }
    REVISION.store(revision, Ordering::SeqCst);
}

/// An `IMarkerData`: 1-based lines and columns; severity Hint 1, Info 2, Warning 4, Error 8.
fn parse_marker(marker: &Value) -> HostDiagnostic {
    let number = |key: &str| marker[key].as_u64().unwrap_or(1).saturating_sub(1) as u32;
    let severity = match marker["severity"].as_u64().unwrap_or(8) {
        8 => 1,
        4 => 2,
        2 => 3,
        _ => 4,
    };
    let code = match &marker["code"] {
        Value::String(code) => Some(code.clone()),
        Value::Number(code) => Some(code.to_string()),
        Value::Object(code) => code.get("value").map(|value| value.as_str().map(str::to_owned).unwrap_or_else(|| value.to_string())),
        _ => None,
    };
    HostDiagnostic {
        start_line: number("startLineNumber"),
        start_character: number("startColumn"),
        end_line: number("endLineNumber"),
        end_character: number("endColumn"),
        severity,
        message: marker["message"].as_str().unwrap_or_default().to_owned(),
        source: marker["source"].as_str().map(str::to_owned),
        code,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn markers_are_kept_per_file_and_cleared_per_owner() {
        let uri = json!({ "scheme": "file", "path": "/c:/p/a.ts" });
        let marker = json!({ "severity": 4, "message": "unused", "startLineNumber": 2, "startColumn": 3, "endLineNumber": 2, "endColumn": 9, "source": "eslint", "code": { "value": "no-unused-vars" } });
        let before = revision();
        apply("$changeMany", &[json!("eslint"), json!([[uri, [marker]]])]);
        assert!(revision() > before);
        let found = for_path("C:\\p\\a.ts");
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].start_line, found[0].start_character, found[0].severity), (1, 2, 2));
        assert_eq!(found[0].code.as_deref(), Some("no-unused-vars"));
        assert_eq!(revision_for("C:\\p\\a.ts"), revision());
        assert_eq!(revision_for("C:\\p\\other.ts"), 0);
        apply("$clear", &[json!("eslint")]);
        assert!(for_path("C:\\p\\a.ts").is_empty());
    }
}
