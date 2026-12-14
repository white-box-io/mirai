//! Most live tabs: past the limit, the least recently used hidden tab that is not busy goes to sleep
//! (the memory saver unloads it; it keeps its address and reloads when shown).

use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use super::*;

const DEFAULT_MAX_LIVE_TABS: usize = 8;
const LIMIT_CHOICES: [usize; 6] = [4, 6, 8, 12, 16, 32];

static MAX_LIVE_TABS: AtomicUsize = AtomicUsize::new(DEFAULT_MAX_LIVE_TABS);

pub(crate) fn max_live_tabs() -> usize {
    MAX_LIVE_TABS.load(Ordering::Relaxed)
}

pub(super) fn apply_saved_max_live_tabs() {
    let saved = agent::store::load_preferences().browser_max_live_tabs;
    MAX_LIVE_TABS.store(if saved == 0 { DEFAULT_MAX_LIVE_TABS } else { saved }, Ordering::Relaxed);
}

fn next_limit(current: usize) -> usize {
    LIMIT_CHOICES.iter().copied().find(|choice| *choice > current).unwrap_or(LIMIT_CHOICES[0])
}

/// The sleeper candidate hidden the longest, when more tabs are alive than `max`.
fn tab_to_sleep(alive: usize, max: usize, candidates: &[(u32, Instant)]) -> Option<u32> {
    if alive <= max {
        return None;
    }
    candidates.iter().min_by_key(|(_, last_seen)| *last_seen).map(|(id, _)| *id)
}

impl MiraiWindow {
    pub(super) fn sleep_tabs_over_limit(&mut self, now: Instant, cx: &mut Context<Self>) {
        loop {
            let alive = self.browsers.values().filter(|browser| browser.engine.is_some()).count();
            let candidates: Vec<(u32, Instant)> = self
                .browsers
                .iter()
                .filter(|(id, browser)| browser.engine.is_some() && !self.browser_may_show(**id) && !self.browser_is_busy(**id, now))
                .map(|(id, browser)| (*id, browser.hidden_since.unwrap_or(now)))
                .collect();
            let Some(id) = tab_to_sleep(alive, max_live_tabs(), &candidates) else { return };
            self.unload_browser_tab(id, cx);
        }
    }

    pub(crate) fn browser_cycle_max_live_tabs(&mut self, cx: &mut Context<Self>) {
        let limit = next_limit(max_live_tabs());
        MAX_LIVE_TABS.store(limit, Ordering::Relaxed);
        let mut preferences = agent::store::load_preferences();
        preferences.browser_max_live_tabs = limit;
        agent::store::save_preferences(&preferences);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::{next_limit, tab_to_sleep};
    use std::time::{Duration, Instant};

    #[::core::prelude::v1::test]
    fn oldest_hidden_tab_sleeps_only_over_the_limit() {
        let start = Instant::now();
        let candidates = [(1, start + Duration::from_secs(30)), (2, start), (3, start + Duration::from_secs(10))];
        assert_eq!(tab_to_sleep(9, 8, &candidates), Some(2));
        assert_eq!(tab_to_sleep(8, 8, &candidates), None);
        assert_eq!(tab_to_sleep(9, 8, &[]), None);
    }

    #[::core::prelude::v1::test]
    fn limit_choices_wrap_around() {
        assert_eq!(next_limit(8), 12);
        assert_eq!(next_limit(32), 4);
        assert_eq!(next_limit(5), 6);
    }
}
