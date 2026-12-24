//! Restore points of a folder without git: a plain copy of its files.

use anyhow::{Result, bail};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::{RestorePlan, thread_dir};

const MAX_COPY_FILES: usize = 3000;
const MAX_COPY_FILE_BYTES: u64 = 5 * 1024 * 1024;
const MAX_COPY_TOTAL_BYTES: u64 = 100 * 1024 * 1024;
const SKIPPED_FOLDERS: [&str; 9] = [".git", "node_modules", "target", "vendor", ".next", "dist", "build", "__pycache__", ".venv"];

fn walk(root: &Path) -> Result<Vec<(String, PathBuf)>> {
    let mut files = Vec::new();
    let mut total = 0u64;
    let mut pending = vec![root.to_path_buf()];
    while let Some(folder) = pending.pop() {
        for entry in std::fs::read_dir(&folder)?.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            let kind = entry.file_type()?;
            if kind.is_dir() {
                if !SKIPPED_FOLDERS.contains(&name.as_str()) {
                    pending.push(path);
                }
            } else if kind.is_file() {
                let size = entry.metadata()?.len();
                if size > MAX_COPY_FILE_BYTES {
                    continue;
                }
                total += size;
                if files.len() >= MAX_COPY_FILES || total > MAX_COPY_TOTAL_BYTES {
                    bail!("folder too big for a copy checkpoint");
                }
                let relative = path.strip_prefix(root)?.to_string_lossy().replace('\\', "/");
                files.push((relative, path));
            }
        }
    }
    Ok(files)
}

/// Copies `source_root/relative` to `target_root/relative`, making the folders it needs.
pub(super) fn copy_file(source_root: &Path, target_root: &Path, relative: &str) -> Result<()> {
    let destination = target_root.join(relative);
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent)?;
    }
    // An emptied folder can sit where the file belongs; a folder with files in it stays and the copy fails.
    if destination.is_dir() {
        let _ = std::fs::remove_dir(&destination);
    }
    std::fs::copy(source_root.join(relative), destination)?;
    Ok(())
}

pub(super) fn take_by_copy(folder: &Path, thread_id: &str, turn: usize) -> Result<()> {
    let files = walk(folder)?;
    let target = thread_dir(thread_id).join(turn.to_string());
    let _ = std::fs::remove_dir_all(&target);
    for (relative, _) in files {
        copy_file(folder, &target, &relative)?;
    }
    std::fs::create_dir_all(&target)?;
    Ok(())
}

pub(super) fn plan_from_copy(folder: &Path, saved_root: &Path) -> Result<RestorePlan> {
    let saved: HashMap<String, PathBuf> = walk(saved_root)?.into_iter().collect();
    let now: HashMap<String, PathBuf> = walk(folder)?.into_iter().collect();
    let mut plan = RestorePlan { changed: Vec::new(), removed: Vec::new() };
    for (relative, saved_file) in &saved {
        let same = now.get(relative).is_some_and(|current| std::fs::read(current).ok() == std::fs::read(saved_file).ok());
        if !same {
            plan.changed.push(relative.clone());
        }
    }
    plan.removed = now.keys().filter(|relative| !saved.contains_key(*relative)).cloned().collect();
    plan.changed.sort();
    plan.removed.sort();
    Ok(plan)
}
