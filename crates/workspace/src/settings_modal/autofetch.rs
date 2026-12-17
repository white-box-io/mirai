//! Git auto fetch (Settings → Git): `git fetch --prune` in the open project every few minutes while the setting is on.

use super::*;
use std::time::{Duration, Instant};

const DEFAULT_INTERVAL_SECONDS: u32 = 180;

/// True when no fetch ran yet, or the last one is older than the interval.
pub(super) fn fetch_due(last_fetch: Option<Instant>, now: Instant, interval_seconds: u32) -> bool {
    let interval = Duration::from_secs(if interval_seconds == 0 { DEFAULT_INTERVAL_SECONDS } else { interval_seconds } as u64);
    last_fetch.is_none_or(|last| now.duration_since(last) >= interval)
}

impl MiraiWindow {
    /// Called every second; starts a background fetch when one is due.
    pub(crate) fn autofetch_tick(&mut self, cx: &mut Context<Self>) {
        let preferences = agent::store::load_preferences();
        if !preferences.git_autofetch || self.project_root.is_empty() {
            return;
        }
        let now = Instant::now();
        if !fetch_due(self.settings_modal.last_fetch, now, preferences.git_autofetch_seconds) {
            return;
        }
        self.settings_modal.last_fetch = Some(now);
        let folder = std::path::PathBuf::from(&self.project_root);
        cx.background_executor()
            .spawn(async move {
                let _ = git_panel::fetch_repository(&folder);
            })
            .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn the_first_fetch_is_due_at_once() {
        assert!(fetch_due(None, Instant::now(), 0));
    }

    #[::core::prelude::v1::test]
    fn a_fetch_is_due_after_the_interval() {
        let start = Instant::now();
        assert!(!fetch_due(Some(start), start + Duration::from_secs(100), 0));
        assert!(fetch_due(Some(start), start + Duration::from_secs(180), 0));
        assert!(!fetch_due(Some(start), start + Duration::from_secs(100), 300));
        assert!(fetch_due(Some(start), start + Duration::from_secs(300), 300));
    }
}
