//! The branch each folder is on, read from `.git` in the background and kept, so drawing never touches the disk.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use gpui_kit::*;

use crate::MmwmWindow;

/// A branch older than this is read again the next time its folder shows.
const FRESH_FOR: Duration = Duration::from_secs(5);

#[derive(Default)]
pub struct Branches {
    known: HashMap<String, (Instant, Option<String>)>,
    reading: Option<String>,
}

impl Branches {
    pub fn of(&self, folder: &str) -> Option<String> {
        self.known.get(folder).and_then(|(_, branch)| branch.clone())
    }

    fn needs_reading(&self, folder: &str) -> bool {
        self.reading.as_deref() != Some(folder) && self.known.get(folder).is_none_or(|(read_at, _)| read_at.elapsed() > FRESH_FOR)
    }
}

/// "main" from `.git/HEAD`, or the short hash of a detached HEAD. In a worktree `.git` is a file that
/// points at the worktree's own git folder ("gitdir: ...").
fn read_branch(folder: &str) -> Option<String> {
    let dot_git = Path::new(folder).join(".git");
    let git_dir = match std::fs::read_to_string(&dot_git) {
        Ok(pointer) => PathBuf::from(pointer.trim().strip_prefix("gitdir:")?.trim()),
        Err(_) => dot_git,
    };
    let head = std::fs::read_to_string(git_dir.join("HEAD")).ok()?;
    let head = head.trim();
    match head.strip_prefix("ref: refs/heads/") {
        Some(branch) => Some(branch.to_string()),
        None => (head.len() >= 7).then(|| head[..7].to_string()),
    }
}

impl MmwmWindow {
    /// Reads the shown folder's branch again when it may be old; what shows it is redrawn only if it changed.
    pub(crate) fn refresh_branch(&mut self, folder: &str, cx: &mut Context<Self>) {
        if folder.is_empty() || !self.branches.needs_reading(folder) {
            return;
        }
        self.branches.reading = Some(folder.to_string());
        let folder = folder.to_string();
        cx.spawn(async move |this, cx| {
            let read_folder = folder.clone();
            let branch = cx.background_executor().spawn(async move { read_branch(&read_folder) }).await;
            let _ = this.update(cx, |this, cx| {
                this.branches.reading = None;
                let before = this.branches.known.insert(folder, (Instant::now(), branch.clone()));
                if before.and_then(|(_, branch)| branch) != branch {
                    this.redraw_page_parts(cx);
                }
            });
        })
        .detach();
    }
}
