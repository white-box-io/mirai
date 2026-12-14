//! Live diff: files a worker touches without sending a diff (OpenCode, shell writes) are read from disk
//! while the turn runs, at most once a second per thread, and once more when the turn ends.

use std::time::{Duration, Instant};

use agent::changes::{self, FileChange};

use crate::{Hub, HubMessage};

const REFRESH_EVERY: Duration = Duration::from_secs(1);

impl Hub {
    pub(crate) fn refresh_disk_diffs(&mut self, thread_index: usize, final_refresh: bool) {
        let recently = self.disk_diff_at.get(&thread_index).is_some_and(|at| at.elapsed() < REFRESH_EVERY);
        if recently && !final_refresh {
            return;
        }
        let thread = &self.threads[thread_index];
        let without_agent_diff: Vec<String> = thread
            .files_touched
            .iter()
            .filter(|path| !thread.changes.iter().any(|change| &change.path == *path && !change.from_disk))
            .cloned()
            .collect();
        if without_agent_diff.is_empty() {
            return;
        }
        self.disk_diff_at.insert(thread_index, Instant::now());
        let messages = self.messages.clone();
        tokio::task::spawn_blocking(move || {
            let found: Vec<FileChange> = without_agent_diff.iter().filter_map(|path| changes::disk_change(path)).collect();
            let _ = messages.send(HubMessage::DiskDiffs { thread_index, changes: found });
        });
    }

    pub(crate) fn on_disk_diffs(&mut self, thread_index: usize, found: Vec<FileChange>) {
        let Some(thread) = self.threads.get_mut(thread_index) else { return };
        for change in found {
            changes::record_from_disk(&mut thread.changes, change);
        }
    }
}
