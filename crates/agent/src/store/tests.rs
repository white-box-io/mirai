use std::path::PathBuf;

use super::prefs_store::{PREFERENCES_CHECKED_AT, TEST_PREFERENCES_PATH, migrate_keep_ready, preferences_cache};
use super::threads_file::{is_valid_json_list, load_threads_file};
use super::*;

fn scratch_folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("mirai-store-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

fn files_named(folder: &std::path::Path, prefix: &str) -> usize {
    std::fs::read_dir(folder).unwrap().flatten().filter(|entry| entry.file_name().to_string_lossy().starts_with(prefix)).count()
}

#[test]
fn a_corrupt_threads_file_is_kept_aside_and_the_backup_is_used() {
    let folder = scratch_folder("corrupt");
    let path = folder.join("threads.json");
    std::fs::write(&path, "{ not json").unwrap();
    std::fs::write(path.with_extension("json.bak"), "[]").unwrap();
    assert!(load_threads_file(&path).is_empty());
    assert!(!path.exists());
    assert_eq!(files_named(&folder, "threads.json.damaged-"), 1);
    assert_eq!(std::fs::read_to_string(path.with_extension("json.bak")).unwrap(), "[]");
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn a_missing_threads_file_loads_empty_and_creates_nothing() {
    let folder = scratch_folder("missing");
    assert!(load_threads_file(&folder.join("threads.json")).is_empty());
    assert_eq!(files_named(&folder, "threads.json"), 0);
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn only_valid_json_lists_may_become_the_backup() {
    let folder = scratch_folder("valid");
    let path = folder.join("threads.json");
    std::fs::write(&path, "[{\"a\":1}]").unwrap();
    assert!(is_valid_json_list(&path));
    std::fs::write(&path, "[{\"a\":").unwrap();
    assert!(!is_valid_json_list(&path));
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn keep_ready_choices_move_into_keep_warm_without_duplicates() {
    let mut preferences = Preferences { keep_warm_accounts: vec!["a".into()], keep_ready_accounts: vec!["a".into(), "b".into()], ..Default::default() };
    migrate_keep_ready(&mut preferences);
    assert_eq!(preferences.keep_warm_accounts, vec!["a".to_string(), "b".to_string()]);
    assert!(preferences.keep_ready_accounts.is_empty());
}

#[test]
fn a_saved_value_loads_before_the_file_lands_and_flush_writes_it() {
    let folder = scratch_folder("prefs");
    let path = folder.join("preferences.json");
    *TEST_PREFERENCES_PATH.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(path.clone());
    *preferences_cache() = None;
    *PREFERENCES_CHECKED_AT.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = None;

    let mut preferences = load_preferences();
    preferences.editor_font_size = 42.;
    save_preferences(&preferences);
    assert_eq!(load_preferences().editor_font_size, 42.);
    assert!(!path.exists());

    flush_preferences();
    let written: Preferences = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(written.editor_font_size, 42.);

    *TEST_PREFERENCES_PATH.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
    *preferences_cache() = None;
    *PREFERENCES_CHECKED_AT.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
    let _ = std::fs::remove_dir_all(&folder);
}
