//! Uninstalling an extension whose files are in use. Its own programs are ended first (`programs`). What still can't
//! be deleted is noted in `~/.mirai/vscode-extensions/.pending-removal.json`: Mirai lists and loads that extension no
//! more, and deletes its folder on a later start, before the extension host loads extensions.

use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

use anyhow::{Context, Result};

use crate::install::vscode_extensions_root;
use crate::openvsx::split_id;
use crate::programs::stop_programs_in;

const PENDING_FILE: &str = ".pending-removal.json";

/// Delete tries before giving up for now; files unlock shortly after their program exits.
const DELETE_TRIES: u32 = 8;
/// Fewer at start, so a folder something else keeps open doesn't hold up every host start.
const START_TRIES: u32 = 2;
const BETWEEN_TRIES: Duration = Duration::from_millis(250);

/// Guards the read-change-write of the pending file.
static PENDING_LOCK: Mutex<()> = Mutex::new(());

/// How an uninstall ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Removal {
    Done,
    /// Some files were still in use. The extension is gone from Mirai; its folder is deleted on the next start.
    AtNextStart,
}

/// Removes an installed extension, ending its own programs first. Blocking: call it off the UI thread.
pub fn uninstall(id: &str) -> Result<Removal> {
    split_id(id)?;
    let root = vscode_extensions_root().context("could not find your home folder")?;
    uninstall_in(&root, id)
}

pub(crate) fn uninstall_in(root: &Path, id: &str) -> Result<Removal> {
    match remove_folder(&root.join(id)) {
        Ok(()) => {
            set_pending(root, id, false)?;
            Ok(Removal::Done)
        }
        Err(error) => {
            eprintln!("mirai: {id} is in use ({error}); removing it on the next start");
            set_pending(root, id, true).with_context(|| format!("{id} is in use and could not be set to go on the next start"))?;
            Ok(Removal::AtNextStart)
        }
    }
}

/// Deletes the folders earlier uninstalls could not. Call it before extensions load; blocking.
pub fn finish_pending_removals() {
    let Some(root) = vscode_extensions_root() else { return };
    for id in pending_ids(&root) {
        match remove_folder_tries(&root.join(&id), START_TRIES) {
            Ok(()) => {
                if let Err(error) = set_pending(&root, &id, false) {
                    eprintln!("mirai: removed {id} but could not update {PENDING_FILE}: {error:#}");
                }
            }
            Err(error) => eprintln!("mirai: could not finish removing extension {id}: {error}"),
        }
    }
}

/// Deletes `folder`, ending programs that run from it and trying again while files unlock. Gone already is fine.
pub(crate) fn remove_folder(folder: &Path) -> std::io::Result<()> {
    remove_folder_tries(folder, DELETE_TRIES)
}

fn remove_folder_tries(folder: &Path, tries: u32) -> std::io::Result<()> {
    let mut last_error = None;
    for _ in 0..tries {
        // Before every try: an extension can start its server again between tries.
        stop_programs_in(folder);
        match std::fs::remove_dir_all(folder) {
            Ok(()) => return Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(error) => last_error = Some(error),
        }
        std::thread::sleep(BETWEEN_TRIES);
    }
    Err(last_error.unwrap_or_else(|| std::io::Error::other("could not delete the folder")))
}

/// Ids (as given at uninstall) waiting to be deleted. Only valid ids, so the file can't point outside `root`.
pub(crate) fn pending_ids(root: &Path) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(root.join(PENDING_FILE)) else { return Vec::new() };
    serde_json::from_str::<Vec<String>>(&text).unwrap_or_default().into_iter().filter(|id| split_id(id).is_ok()).collect()
}

/// Adds or drops `id` in the pending file; writes nothing when it is already so.
pub(crate) fn set_pending(root: &Path, id: &str, pending: bool) -> Result<()> {
    let _guard = PENDING_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut ids = pending_ids(root);
    if ids.iter().any(|existing| existing.eq_ignore_ascii_case(id)) == pending {
        return Ok(());
    }
    ids.retain(|existing| !existing.eq_ignore_ascii_case(id));
    if pending {
        ids.push(id.to_string());
    }
    let file = root.join(PENDING_FILE);
    if ids.is_empty() {
        return match std::fs::remove_file(&file) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error).with_context(|| format!("removing {}", file.display())),
            _ => Ok(()),
        };
    }
    std::fs::create_dir_all(root)?;
    std::fs::write(&file, serde_json::to_vec_pretty(&ids)?).with_context(|| format!("writing {}", file.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::install::installed_in;
    use crate::test_folder;

    fn add(root: &Path, id: &str) {
        let folder = root.join(id);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("package.json"), br#"{"name": "x", "version": "1.0.0"}"#).unwrap();
    }

    #[test]
    fn uninstall_deletes_and_clears_pending() {
        let root = test_folder("remove");
        add(&root, "pub.x");
        set_pending(&root, "pub.x", true).unwrap();
        let removal = uninstall_in(&root, "pub.x").unwrap();
        let (gone, pending) = (!root.join("pub.x").exists(), pending_ids(&root));
        std::fs::remove_dir_all(&root).ok();
        assert_eq!(removal, Removal::Done);
        assert!(gone);
        assert!(pending.is_empty());
    }

    #[test]
    fn pending_extensions_are_not_listed() {
        let root = test_folder("remove-pending");
        add(&root, "pub.x");
        add(&root, "pub.y");
        set_pending(&root, "PUB.Y", true).unwrap();
        let listed = installed_in(&root);
        std::fs::remove_dir_all(&root).ok();
        assert_eq!(listed.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), vec!["pub.x"]);
    }

    #[test]
    fn pending_file_ignores_bad_ids() {
        let root = test_folder("remove-bad");
        std::fs::write(root.join(PENDING_FILE), br#"["../evil.x", "pub.ok"]"#).unwrap();
        let ids = pending_ids(&root);
        std::fs::remove_dir_all(&root).ok();
        assert_eq!(ids, vec!["pub.ok".to_string()]);
    }
}
