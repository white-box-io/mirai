//! Watches the open folders of the tree. A change only raises a flag; the panel polls it, which debounces bursts.

use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher as _};
use crate::watch_filter::EventFilter;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Reloads are at least this far apart.
pub const MIN_RELOAD_GAP: Duration = Duration::from_secs(1);

pub fn reload_due(last_reload: Option<Instant>, now: Instant, minimum_gap: Duration) -> bool {
    last_reload.is_none_or(|last| now.saturating_duration_since(last) >= minimum_gap)
}

/// While the OS watcher is unavailable the folders are re-read this often.
pub const POLL_INTERVAL: Duration = Duration::from_secs(3);

pub const POLLING_NOTICE: &str = "File watching isn't available here; refreshing every few seconds";

pub struct FolderWatcher {
    watcher: Option<RecommendedWatcher>,
    watched_root: Option<PathBuf>,
    changed: Arc<AtomicBool>,
    filter: Arc<Mutex<EventFilter>>,
    polling: bool,
    notice_due: bool,
    last_poll: Instant,
}

impl FolderWatcher {
    pub fn new() -> Self {
        let changed = Arc::new(AtomicBool::new(false));
        let filter = Arc::new(Mutex::new(EventFilter::default()));
        let flag = changed.clone();
        let event_filter = filter.clone();
        let watcher = notify::recommended_watcher(move |result: notify::Result<notify::Event>| {
            let Ok(event) = result else { return };
            if matches!(event.kind, EventKind::Access(_)) {
                return;
            }
            let matters = event_filter.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).event_matters(&event.paths);
            if matters {
                flag.store(true, Ordering::SeqCst);
            }
        })
        .ok();
        Self { watcher, watched_root: None, changed, filter, polling: false, notice_due: false, last_poll: Instant::now() }
    }

    /// Watches the whole root recursively and reads its ignore rules so events in ignored folders are dropped.
    /// If the OS cannot watch it (network drive, UNC path), the folder is polled instead.
    pub fn set_root(&mut self, root: &Path) {
        if self.watched_root.as_deref() == Some(root) {
            return;
        }
        *self.filter.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = EventFilter::for_root(root);
        self.stop_watching_old_root();
        let started = self.watcher.as_mut().is_some_and(|watcher| watcher.watch(root, RecursiveMode::Recursive).is_ok());
        self.watched_root = Some(root.to_path_buf());
        if !started {
            self.start_polling();
        } else {
            self.polling = false;
        }
    }

    fn stop_watching_old_root(&mut self) {
        let (Some(watcher), Some(old_root)) = (self.watcher.as_mut(), self.watched_root.take()) else { return };
        let _ = watcher.unwatch(&old_root);
    }

    fn start_polling(&mut self) {
        if !self.polling {
            self.notice_due = true;
        }
        self.polling = true;
        self.last_poll = Instant::now();
    }

    /// True once, the first time polling replaces watching.
    pub fn take_polling_notice(&mut self) -> bool {
        std::mem::take(&mut self.notice_due)
    }

    pub fn take_changed(&mut self) -> bool {
        if self.polling && poll_due(self.last_poll, Instant::now()) {
            self.last_poll = Instant::now();
            return true;
        }
        self.changed.swap(false, Ordering::SeqCst)
    }
}

pub fn poll_due(last_poll: Instant, now: Instant) -> bool {
    now.saturating_duration_since(last_poll) >= POLL_INTERVAL
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn reloads_wait_for_the_minimum_gap() {
        let start = Instant::now();
        assert!(reload_due(None, start, MIN_RELOAD_GAP));
        assert!(!reload_due(Some(start), start + Duration::from_millis(900), MIN_RELOAD_GAP));
        assert!(reload_due(Some(start), start + Duration::from_secs(1), MIN_RELOAD_GAP));
    }

    #[::core::prelude::v1::test]
    fn polling_fires_every_three_seconds() {
        let start = Instant::now();
        assert!(!poll_due(start, start + Duration::from_secs(2)));
        assert!(poll_due(start, start + Duration::from_secs(3)));
    }
}
