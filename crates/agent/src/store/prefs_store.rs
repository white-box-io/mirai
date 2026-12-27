//! `preferences.json`: the in-memory cache is authoritative while a save is queued or just written;
//! the background writer serializes and syncs `settings.json`.

use super::{Preferences, prefs_writer};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

fn home_folder() -> PathBuf {
    paths::mirai_dir()
}

/// The last parsed preferences and the file time they came from. Drawing code reads preferences often, so
/// the file is parsed again only when its time changes (another process or a hand edit).
pub(super) struct CachedPreferences {
    path: PathBuf,
    file_time: Option<std::time::SystemTime>,
    preferences: Preferences,
    /// A save of ours has not reached the disk yet; the cache holds the newest value.
    pending: bool,
    generation: u64,
}

static PREFERENCES_CACHE: Mutex<Option<CachedPreferences>> = Mutex::new(None);

pub(super) fn preferences_cache() -> std::sync::MutexGuard<'static, Option<CachedPreferences>> {
    PREFERENCES_CACHE.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
pub(super) static TEST_PREFERENCES_PATH: Mutex<Option<PathBuf>> = Mutex::new(None);

pub(crate) fn preferences_path() -> PathBuf {
    #[cfg(test)]
    if let Some(path) = TEST_PREFERENCES_PATH.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).as_ref() {
        return path.clone();
    }
    home_folder().join("preferences.json")
}

fn file_time(path: &std::path::Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(path).and_then(|meta| meta.modified()).ok()
}

/// The file is checked for outside edits at most this often; the UI asks for preferences many times a frame.
const PREFERENCES_RECHECK: std::time::Duration = std::time::Duration::from_millis(250);
pub(super) static PREFERENCES_CHECKED_AT: Mutex<Option<std::time::Instant>> = Mutex::new(None);

fn preferences_checked_recently() -> bool {
    let mut checked_at = PREFERENCES_CHECKED_AT.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if checked_at.is_some_and(|time| time.elapsed() < PREFERENCES_RECHECK) {
        return true;
    }
    *checked_at = Some(std::time::Instant::now());
    false
}

pub fn load_preferences() -> Preferences {
    if preferences_checked_recently()
        && let Some(preferences) = preferences_cache().as_ref().map(|cached| cached.preferences.clone())
    {
        return preferences;
    }
    let path = preferences_path();
    let modified = file_time(&path);
    let mut cache = preferences_cache();
    if let Some(cached) = cache.as_ref()
        && cached.path == path
        && (cached.pending || cached.file_time == modified)
    {
        return cached.preferences.clone();
    }
    let mut preferences = read_preferences_file(&path);
    migrate_keep_ready(&mut preferences);
    super::look::adopt_current_look(&mut preferences);
    let generation = cache.as_ref().map_or(0, |cached| cached.generation);
    *cache = Some(CachedPreferences { path, file_time: modified, preferences: preferences.clone(), pending: false, generation });
    preferences
}

/// Missing file: defaults. Unparsable file: defaults, and the file is kept aside instead of being overwritten.
fn read_preferences_file(path: &std::path::Path) -> Preferences {
    let Ok(text) = std::fs::read_to_string(path) else { return Preferences::default() };
    serde_json::from_str(&text).unwrap_or_else(|_| {
        quarantine_corrupt_file(path);
        Preferences::default()
    })
}

/// The old "Keep ready" accounts become "Keep warm" accounts; the old list is emptied so the next save drops it.
pub(super) fn migrate_keep_ready(preferences: &mut Preferences) {
    for account_id in std::mem::take(&mut preferences.keep_ready_accounts) {
        if !preferences.keep_warm_accounts.contains(&account_id) {
            preferences.keep_warm_accounts.push(account_id);
        }
    }
}

static PREFERENCES_REVISION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Goes up on every save of the preferences, so a window can tell cheaply that something changed.
pub fn preferences_revision() -> u64 {
    PREFERENCES_REVISION.load(std::sync::atomic::Ordering::Relaxed)
}

static PREFERENCES_WRITER: Mutex<Option<std::sync::mpsc::Sender<prefs_writer::Request>>> = Mutex::new(None);

fn writer_sender() -> Option<std::sync::mpsc::Sender<prefs_writer::Request>> {
    let mut writer = PREFERENCES_WRITER.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if writer.is_none() {
        *writer = prefs_writer::spawn(preferences_path(), Arc::new(preferences_written));
    }
    writer.clone()
}

/// Runs on the writer thread after the file is written (or found unchanged).
fn preferences_written(preferences: &Preferences, generation: u64) {
    {
        let mut cache = preferences_cache();
        if let Some(cached) = cache.as_mut()
            && cached.pending
            && cached.generation == generation
        {
            cached.pending = false;
            cached.file_time = file_time(&cached.path);
        }
    }
    crate::user_settings::json_file::write_for(preferences);
}

/// The new value is in the cache and queued for the writer; disk work happens there.
pub fn save_preferences(preferences: &Preferences) {
    PREFERENCES_REVISION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    super::WORKING_ANIMATION_CACHE.store(super::working_animation_code(preferences.working_animation), std::sync::atomic::Ordering::Relaxed);
    let path = preferences_path();
    let generation = {
        let mut cache = preferences_cache();
        let generation = cache.as_ref().map_or(0, |cached| cached.generation) + 1;
        *cache = Some(CachedPreferences {
            path,
            file_time: None,
            preferences: preferences.clone(),
            pending: true,
            generation,
        });
        generation
    };
    let queued = writer_sender().is_some_and(|sender| {
        sender.send(prefs_writer::Request::Save { preferences: preferences.clone(), generation }).is_ok()
    });
    if !queued {
        prefs_writer::write_now(&preferences_path(), preferences);
        preferences_written(preferences, generation);
    }
}

/// Blocks until every queued preferences save has reached the disk.
pub fn flush_preferences() {
    if let Some(sender) = writer_sender() {
        prefs_writer::flush(&sender);
    }
}

/// Moves an unreadable file aside as `<name>.damaged-<unix seconds>` so a later save cannot overwrite it.
pub(super) fn quarantine_corrupt_file(path: &std::path::Path) {
    match paths::safe_file::quarantine_damaged(path) {
        Some(damaged_path) => eprintln!("{} could not be read; kept as {}", path.display(), damaged_path.display()),
        None => eprintln!("{} could not be read and could not be moved aside", path.display()),
    }
}
