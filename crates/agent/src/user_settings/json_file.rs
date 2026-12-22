//! `~/.mirai/settings.json`: the settings that differ from their defaults, under dotted names like "editor.fontSize".
//! Written on every change. Read at start and when the file changes on disk, so editing it by hand works too.
//! A key missing from the file means "default". Keys Mirai does not know are kept as they are.

use serde_json::{Map, Value};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

use super::schema;
use crate::store::Preferences;

pub fn settings_file() -> PathBuf {
    paths::mirai_dir().join("settings.json")
}

/// What an outside edit of the file did.
#[derive(Debug, PartialEq, Eq)]
pub enum SyncResult {
    Unchanged,
    Applied,
    Invalid(String),
}

/// The file time and length seen last, by us writing or reading, so our own write is not read back.
#[derive(Clone, Copy, PartialEq, Eq)]
struct FileFingerprint {
    modified: Option<SystemTime>,
    length: u64,
}

static SEEN_STAMP: Mutex<Option<FileFingerprint>> = Mutex::new(None);

fn file_fingerprint(path: &Path) -> Option<FileFingerprint> {
    let metadata = std::fs::metadata(path).ok()?;
    Some(FileFingerprint { modified: metadata.modified().ok(), length: metadata.len() })
}

fn remember_stamp(path: &Path) {
    *SEEN_STAMP.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = file_fingerprint(path);
}

fn take_changed_fingerprint(path: &Path, seen: &Mutex<Option<FileFingerprint>>) -> Option<FileFingerprint> {
    let current = file_fingerprint(path)?;
    let mut known = seen.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if *known == Some(current) {
        return None;
    }
    *known = Some(current);
    Some(current)
}

/// The non-default settings of `preferences`.
pub fn changed_settings(preferences: &Preferences) -> Map<String, Value> {
    schema::all().iter().filter(|definition| definition.is_changed(preferences)).map(|definition| (definition.key.to_string(), definition.read(preferences))).collect()
}

/// Sets every known setting from `settings`: a listed key takes its value, a missing key goes back to its default.
/// Values of the wrong type or out of range are skipped (the setting keeps its value) and counted.
pub fn apply_settings(preferences: &mut Preferences, settings: &Map<String, Value>) -> usize {
    let mut skipped = 0;
    for definition in schema::all() {
        match settings.get(definition.key) {
            Some(value) => {
                if !definition.write(preferences, value) {
                    skipped += 1;
                }
            }
            None => definition.reset(preferences),
        }
    }
    skipped
}

fn parse_object(text: &str) -> Result<Map<String, Value>, String> {
    if text.trim().is_empty() {
        return Ok(Map::new());
    }
    match serde_json::from_str::<Value>(text) {
        Ok(Value::Object(object)) => Ok(object),
        Ok(_) => Err("settings.json must be an object".to_string()),
        Err(error) => Err(format!("settings.json is not valid JSON: {error}")),
    }
}

/// The file's content with our keys replaced by the non-default settings of `preferences`; unknown keys stay.
fn merged_with_file(existing: &Map<String, Value>, preferences: &Preferences) -> Map<String, Value> {
    let mut merged: Map<String, Value> = existing.iter().filter(|(key, _)| schema::find(key).is_none()).map(|(key, value)| (key.clone(), value.clone())).collect();
    merged.extend(changed_settings(preferences));
    merged
}

/// Writes the file when its settings differ from `preferences`. An unreadable file is left alone (maybe mid-edit).
pub fn write_to(path: &Path, preferences: &Preferences) {
    let existing_text = std::fs::read_to_string(path).unwrap_or_default();
    let Ok(existing) = parse_object(&existing_text) else { return };
    let merged = merged_with_file(&existing, preferences);
    let missing_file = !path.exists();
    if !missing_file && merged == existing {
        return;
    }
    let Ok(bytes) = serde_json::to_vec_pretty(&merged) else { return };
    if let Some(folder) = path.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
    if paths::safe_file::atomic_write(path, &bytes).is_ok() {
        remember_stamp(path);
    }
}

/// Called after every save of the preferences.
pub fn write_for(preferences: &Preferences) {
    write_to(&settings_file(), preferences);
}

/// Reads `path` into `preferences`. Ok(true) when a setting changed.
pub fn read_from(path: &Path, preferences: &mut Preferences) -> Result<bool, String> {
    let text = std::fs::read_to_string(path).map_err(|error| format!("could not read settings.json: {error}"))?;
    let settings = parse_object(&text)?;
    let before = changed_settings(preferences);
    apply_settings(preferences, &settings);
    Ok(before != changed_settings(preferences))
}

/// Makes sure the file exists (so "Open settings.json" has something to open) and gives its path.
pub fn ensure_file() -> PathBuf {
    let path = settings_file();
    if !path.exists() {
        write_to(&path, &crate::store::load_preferences());
    }
    path
}

/// True when `settings` was written before `preferences`: it is an old copy (a write of it was missed), not a hand edit.
fn is_older_than(settings: &Path, preferences: &Path) -> bool {
    let modified = |path: &Path| std::fs::metadata(path).and_then(|meta| meta.modified()).ok();
    match (modified(settings), modified(preferences)) {
        (Some(settings_time), Some(preferences_time)) => settings_time < preferences_time,
        _ => false,
    }
}

/// Reads the file when it changed on disk since we last wrote or read it. Cheap: one stat when nothing changed.
/// A file older than preferences.json (seen at start, or after a missed write) is not read back, because that
/// would put every newer choice, like UI sounds switched on, back to its default; it is rewritten instead.
pub fn sync_from_file() -> SyncResult {
    let path = settings_file();
    if take_changed_fingerprint(&path, &SEEN_STAMP).is_none() {
        return SyncResult::Unchanged;
    }
    if is_older_than(&path, &crate::store::preferences_path()) {
        write_to(&path, &crate::store::load_preferences());
        return SyncResult::Unchanged;
    }
    let mut preferences = crate::store::load_preferences();
    match read_from(&path, &mut preferences) {
        Ok(true) => {
            crate::store::save_preferences(&preferences);
            SyncResult::Applied
        }
        Ok(false) => SyncResult::Unchanged,
        Err(message) => SyncResult::Invalid(message),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn scratch_file(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("mirai-settings-json-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder.join("settings.json")
    }

    fn changed_preferences() -> Preferences {
        let mut preferences = Preferences::default();
        preferences.editor_font_size = 18.;
        preferences.editor_no_wrap = true;
        preferences.files_exclude = vec!["**/node_modules".into()];
        preferences.ui_corners = "soft".into();
        preferences
    }

    #[test]
    fn only_non_default_keys_are_written_with_dotted_names() {
        let path = scratch_file("keys");
        write_to(&path, &changed_preferences());
        let written: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(written, json!({ "editor.fontSize": 18, "editor.wordWrap": false, "files.exclude": ["**/node_modules"], "ui.corners": "soft" }));
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn writing_then_reading_gives_back_the_same_preferences() {
        let path = scratch_file("round-trip");
        let original = changed_preferences();
        write_to(&path, &original);
        let mut loaded = Preferences::default();
        assert_eq!(read_from(&path, &mut loaded), Ok(true));
        assert_eq!(changed_settings(&loaded), changed_settings(&original));
        assert_eq!(loaded.editor_font_size, 18.);
        assert!(loaded.editor_no_wrap);
        assert_eq!(loaded.ui_corners, "soft");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn a_key_removed_from_the_file_goes_back_to_its_default() {
        let path = scratch_file("remove-key");
        std::fs::write(&path, r#"{ "editor.fontSize": 20 }"#).unwrap();
        let mut preferences = changed_preferences();
        read_from(&path, &mut preferences).unwrap();
        assert_eq!(preferences.editor_font_size, 20.);
        assert!(!preferences.editor_no_wrap);
        assert!(preferences.files_exclude.is_empty());
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn unknown_keys_survive_a_write_and_bad_values_are_skipped() {
        let path = scratch_file("unknown");
        std::fs::write(&path, r#"{ "my.note": "keep me", "editor.fontSize": "huge" }"#).unwrap();
        let mut preferences = Preferences::default();
        assert_eq!(read_from(&path, &mut preferences), Ok(false));
        preferences.insert_final_newline = true;
        write_to(&path, &preferences);
        let written: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(written, json!({ "my.note": "keep me", "files.insertFinalNewline": true }));
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn settings_watch_skips_the_unchanged_file() {
        let path = scratch_file("watch-unchanged");
        std::fs::write(&path, r#"{ "editor.fontSize": 18 }"#).unwrap();
        let seen = Mutex::new(None);
        assert!(take_changed_fingerprint(&path, &seen).is_some());
        assert!(take_changed_fingerprint(&path, &seen).is_none());
        std::fs::write(&path, r#"{ "editor.fontSize": 18, "editor.lineHeight": 1.5 }"#).unwrap();
        assert!(take_changed_fingerprint(&path, &seen).is_some());
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn a_settings_file_older_than_the_preferences_is_seen_as_an_old_copy() {
        let settings = scratch_file("older");
        let preferences = settings.with_file_name("preferences.json");
        std::fs::write(&settings, "{}").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(30));
        std::fs::write(&preferences, "{}").unwrap();
        assert!(is_older_than(&settings, &preferences));
        std::thread::sleep(std::time::Duration::from_millis(30));
        std::fs::write(&settings, r#"{ "sounds.enabled": false }"#).unwrap();
        assert!(!is_older_than(&settings, &preferences));
        let _ = std::fs::remove_dir_all(settings.parent().unwrap());
    }

    #[test]
    fn sounds_are_on_by_default_and_off_is_written_to_the_file() {
        let path = scratch_file("sounds");
        let mut preferences = Preferences::default();
        assert!(changed_settings(&preferences).get("sounds.enabled").is_none());
        preferences.ui_sounds_off = true;
        write_to(&path, &preferences);
        let written: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(written, json!({ "sounds.enabled": false }));
        let old: Preferences = serde_json::from_str(r#"{ "ui_sounds": false }"#).unwrap();
        assert!(!old.ui_sounds_off, "the old off value is ignored, so sounds start on");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn a_file_with_broken_json_is_reported_and_never_overwritten() {
        let path = scratch_file("broken");
        std::fs::write(&path, "{ \"editor.fontSize\": ").unwrap();
        let mut preferences = Preferences::default();
        assert!(read_from(&path, &mut preferences).is_err());
        write_to(&path, &changed_preferences());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ \"editor.fontSize\": ");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }
}
