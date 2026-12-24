//! The undo slot of a thread: the files the last restore touched, as they were right before it.
//! `<thread>/undo/files/` holds the copies, `<thread>/undo/manifest.json` which paths had a file and which had none.

use anyhow::{Context as _, Result, bail};
use std::collections::HashMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use super::copy::copy_file;
use super::restore::remove_file_if_there;
use super::{lock_work, thread_dir};

/// Which threads have an undo slot, so the chat can ask without touching the disk each frame.
static KNOWN_UNDO: Mutex<Option<HashMap<String, bool>>> = Mutex::new(None);

fn undo_dir(thread_id: &str) -> PathBuf {
    thread_dir(thread_id).join("undo")
}

fn with_known<R>(change: impl FnOnce(&mut HashMap<String, bool>) -> R) -> R {
    let mut known = KNOWN_UNDO.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    change(known.get_or_insert_with(HashMap::new))
}

/// True when the last restore of this thread can be taken back.
pub fn can_undo_restore(thread_id: &str) -> bool {
    with_known(|known| *known.entry(thread_id.to_string()).or_insert_with(|| undo_dir(thread_id).join("manifest.json").is_file()))
}

pub(super) fn forget_undo(thread_id: &str) {
    with_known(|known| known.remove(thread_id));
}

pub(super) fn prune_undo(active: &std::collections::HashSet<&str>) {
    with_known(|known| known.retain(|thread_id, _| active.contains(thread_id.as_str())));
}

fn has_file(path: &Path) -> Result<bool> {
    match std::fs::metadata(path) {
        Ok(metadata) => Ok(metadata.is_file()),
        Err(error) if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => Ok(false),
        Err(error) => Err(error).with_context(|| format!("could not read {}", path.display())),
    }
}

/// Replaces the slot with the current state of `paths`. On failure the old slot stays.
pub(super) fn save_undo(thread_id: &str, folder: &Path, paths: &[&str]) -> Result<()> {
    let building = thread_dir(thread_id).join("undo.new");
    let _ = std::fs::remove_dir_all(&building);
    let files = building.join("files");
    std::fs::create_dir_all(&files)?;
    let (mut saved, mut missing) = (Vec::new(), Vec::new());
    for &relative in paths {
        if has_file(&folder.join(relative))? {
            copy_file(folder, &files, relative)?;
            saved.push(relative);
        } else {
            missing.push(relative);
        }
    }
    let manifest = serde_json::json!({ "folder": folder.to_string_lossy(), "saved": saved, "missing": missing });
    std::fs::write(building.join("manifest.json"), manifest.to_string())?;
    let slot = undo_dir(thread_id);
    if slot.exists() {
        std::fs::remove_dir_all(&slot)?;
    }
    std::fs::rename(&building, &slot)?;
    with_known(|known| known.insert(thread_id.to_string(), true));
    Ok(())
}

fn paths_in(manifest: &serde_json::Value, key: &str) -> Vec<String> {
    manifest[key].as_array().map(|paths| paths.iter().filter_map(|path| path.as_str().map(String::from)).collect()).unwrap_or_default()
}

/// Puts back exactly the files the last restore touched, then clears the slot. Blocking. Returns how many.
pub fn undo_restore(thread_id: &str) -> Result<usize> {
    let _guard = lock_work();
    let slot = undo_dir(thread_id);
    let Ok(text) = std::fs::read_to_string(slot.join("manifest.json")) else { bail!("there is no restore to undo") };
    let manifest: serde_json::Value = serde_json::from_str(&text).context("the undo point is damaged")?;
    let folder = PathBuf::from(manifest["folder"].as_str().context("the undo point has no folder")?);
    let (saved, missing) = (paths_in(&manifest, "saved"), paths_in(&manifest, "missing"));
    for relative in &missing {
        remove_file_if_there(&folder.join(relative))?;
    }
    for relative in &saved {
        copy_file(&slot.join("files"), &folder, relative)?;
    }
    let _ = std::fs::remove_dir_all(&slot);
    with_known(|known| known.insert(thread_id.to_string(), false));
    Ok(saved.len() + missing.len())
}
