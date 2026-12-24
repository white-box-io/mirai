//! Restore points taken before each agent turn, so "Restore to here" can put the project's files back.
//!
//! In a git repo the snapshot is a commit (never on a branch) under `refs/mirai/checkpoints/<thread>/<turn>`,
//! built with a private index file: your index, branches and stash are never touched. Outside git the files
//! are copied to `~/.mirai/checkpoints/<thread>/<turn>/`. `<turn>` is the chat item index of the user message
//! that started the turn. The last `KEEP_PER_THREAD` points of a thread are kept.
//!
//! A restore first saves the files it is about to touch in the thread's undo slot.

use anyhow::{Context as _, Result, bail};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

mod copy;
mod git;
mod restore;
#[cfg(test)]
mod tests;
mod undo;

pub use restore::{RestoreDone, restore, restore_files};
pub use undo::{can_undo_restore, undo_restore};

const KEEP_PER_THREAD: usize = 20;

/// One git or copy job at a time: two turns must not write the same private index.
static WORK_LOCK: Mutex<()> = Mutex::new(());
/// Turns that have a restore point, per thread, so the chat can ask without touching the disk each frame.
static KNOWN_TURNS: Mutex<Option<HashMap<String, Vec<usize>>>> = Mutex::new(None);

/// What a restore would do, relative to the folder the snapshot was taken in.
pub struct RestorePlan {
    pub changed: Vec<String>,
    pub removed: Vec<String>,
}

impl RestorePlan {
    pub fn is_empty(&self) -> bool {
        self.changed.is_empty() && self.removed.is_empty()
    }
}

/// One saved restore point.
struct Point {
    folder: PathBuf,
    /// The copied files, for a folder without git.
    copy: Option<PathBuf>,
}

fn lock_work() -> MutexGuard<'static, ()> {
    WORK_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn thread_dir(thread_id: &str) -> PathBuf {
    let safe: String = thread_id.chars().map(|letter| if letter.is_ascii_alphanumeric() || letter == '-' || letter == '_' { letter } else { '_' }).collect();
    paths::mirai_dir().join("checkpoints").join(safe)
}

fn meta_path(thread_id: &str) -> PathBuf {
    thread_dir(thread_id).join("meta.json")
}

fn read_meta(thread_id: &str) -> serde_json::Value {
    std::fs::read_to_string(meta_path(thread_id)).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_else(|| serde_json::json!({}))
}

fn write_meta(thread_id: &str, folder: &str, turns: &[usize]) {
    let meta = serde_json::json!({ "folder": folder, "turns": turns });
    let _ = std::fs::create_dir_all(thread_dir(thread_id));
    let _ = std::fs::write(meta_path(thread_id), meta.to_string());
}

fn turns_from_meta(meta: &serde_json::Value) -> Vec<usize> {
    meta["turns"].as_array().map(|turns| turns.iter().filter_map(|turn| turn.as_u64().map(|turn| turn as usize)).collect()).unwrap_or_default()
}

/// True when a restore point exists for the turn that started at chat item `turn`.
pub fn has(thread_id: &str, turn: usize) -> bool {
    let mut known = KNOWN_TURNS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let known = known.get_or_insert_with(HashMap::new);
    known.entry(thread_id.to_string()).or_insert_with(|| turns_from_meta(&read_meta(thread_id))).contains(&turn)
}

fn remember_turns(thread_id: &str, turns: &[usize]) {
    let mut known = KNOWN_TURNS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    known.get_or_insert_with(HashMap::new).insert(thread_id.to_string(), turns.to_vec());
}

/// Drops the cached turn list and checkpoint folder of a deleted thread.
pub fn forget_thread(thread_id: &str) {
    let mut known = KNOWN_TURNS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(known) = known.as_mut() {
        known.remove(thread_id);
    }
    undo::forget_undo(thread_id);
    let _ = std::fs::remove_dir_all(thread_dir(thread_id));
}

/// Drops cached turn lists of threads no longer in the hub.
pub fn prune_absent_threads(active: &std::collections::HashSet<&str>) {
    let mut known = KNOWN_TURNS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(known) = known.as_mut() {
        known.retain(|thread_id, _| active.contains(thread_id.as_str()));
    }
    undo::prune_undo(active);
}

/// Takes the restore point for the turn starting at chat item `turn`. Blocking: call off the UI thread.
/// Silent on failure: a missing checkpoint must never stop the turn.
pub fn take(folder: &str, thread_id: &str, turn: usize) {
    let _guard = lock_work();
    let folder_path = Path::new(folder);
    if !folder_path.is_dir() {
        return;
    }
    let outcome = match git::repo_root(folder_path) {
        Some(root) => git::take_in_git(&root, thread_id, turn).map(|_| root.to_string_lossy().into_owned()),
        None => copy::take_by_copy(folder_path, thread_id, turn).map(|_| folder.to_string()),
    };
    let Ok(root) = outcome else { return };
    let mut turns = turns_from_meta(&read_meta(thread_id));
    turns.retain(|&known| known != turn);
    turns.push(turn);
    turns.sort_unstable();
    while turns.len() > KEEP_PER_THREAD {
        let oldest = turns.remove(0);
        drop_point(&root, thread_id, oldest);
    }
    write_meta(thread_id, &root, &turns);
    remember_turns(thread_id, &turns);
}

fn drop_point(root: &str, thread_id: &str, turn: usize) {
    git::drop_ref(Path::new(root), thread_id, turn);
    let _ = std::fs::remove_dir_all(thread_dir(thread_id).join(turn.to_string()));
}

fn load_point(thread_id: &str, turn: usize) -> Result<Point> {
    let meta = read_meta(thread_id);
    if !turns_from_meta(&meta).contains(&turn) {
        bail!("no restore point for this turn");
    }
    let folder = PathBuf::from(meta["folder"].as_str().context("restore point has no folder")?);
    let copy = Some(thread_dir(thread_id).join(turn.to_string())).filter(|saved| saved.is_dir());
    Ok(Point { folder, copy })
}

fn plan_point(point: &Point, thread_id: &str, turn: usize) -> Result<RestorePlan> {
    match &point.copy {
        Some(saved_root) => copy::plan_from_copy(&point.folder, saved_root),
        None => git::plan_from_git(&point.folder, thread_id, turn),
    }
}

/// Files that a restore would rewrite or remove. Blocking.
pub fn plan_restore(thread_id: &str, turn: usize) -> Result<RestorePlan> {
    let _guard = lock_work();
    plan_point(&load_point(thread_id, turn)?, thread_id, turn)
}
