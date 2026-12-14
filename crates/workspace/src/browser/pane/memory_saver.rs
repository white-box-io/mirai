//! Tab memory saver, like Chrome and Edge: hidden tabs pause after 30 s and unload after 10 min
//! (they keep their address and reload when shown). When the PC runs low on memory, the hidden tab
//! that was used longest ago unloads first. Tabs playing sound, or used by an agent lately, stay awake.

use std::time::Instant;

use super::*;

const CHECK_EVERY: Duration = Duration::from_secs(5);
const PAUSE_AFTER: Duration = Duration::from_secs(30);
const UNLOAD_AFTER: Duration = Duration::from_secs(10 * 60);
const AGENT_GRACE: Duration = Duration::from_secs(10 * 60);
const LOW_MEMORY_BYTES: u64 = 1024 * 1024 * 1024;

fn free_memory_bytes() -> Option<u64> {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut status = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..unsafe { std::mem::zeroed() } };
    (unsafe { GlobalMemoryStatusEx(&mut status) } != 0).then_some(status.ullAvailPhys)
}

#[derive(PartialEq, Debug)]
enum TabRest {
    Awake,
    Pause,
    Unload,
}

fn rest_for(hidden_for: Option<Duration>, busy: bool) -> TabRest {
    match hidden_for {
        _ if busy => TabRest::Awake,
        Some(hidden_for) if hidden_for >= UNLOAD_AFTER => TabRest::Unload,
        Some(hidden_for) if hidden_for >= PAUSE_AFTER => TabRest::Pause,
        _ => TabRest::Awake,
    }
}

impl MiraiWindow {
    pub(crate) fn start_memory_saver(&mut self, cx: &mut Context<Self>) {
        let task = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(CHECK_EVERY).await;
                if this.update(cx, |this, cx| this.rest_hidden_tabs(cx)).is_err() {
                    break;
                }
            }
        });
        self.browser_shared._tasks.push(task);
    }

    pub(super) fn browser_is_busy(&self, id: u32, now: Instant) -> bool {
        let Some(browser) = self.browsers.get(&id) else { return true };
        let agent_used_lately = browser.last_agent_use.is_some_and(|used| now.duration_since(used) < AGENT_GRACE);
        browser.playing_audio || browser.loading || agent_used_lately || browser.agent_active > 0 || !browser.agent_queue.is_empty()
    }

    fn rest_hidden_tabs(&mut self, cx: &mut Context<Self>) {
        let now = Instant::now();
        let ids: Vec<u32> = self.browsers.keys().copied().collect();
        for id in &ids {
            let shown = self.browser_may_show(*id);
            let busy = self.browser_is_busy(*id, now);
            let Some(browser) = self.browsers.get_mut(id) else { continue };
            if shown {
                browser.hidden_since = None;
                if browser.suspended {
                    browser.suspended = false;
                    if let Some(engine) = &browser.engine {
                        engine.resume();
                    }
                }
                continue;
            }
            let hidden_since = *browser.hidden_since.get_or_insert(now);
            match rest_for(Some(now.duration_since(hidden_since)), busy) {
                TabRest::Unload => self.unload_browser_tab(*id, cx),
                TabRest::Pause if !browser.suspended && browser.engine.is_some() => {
                    browser.suspended = true;
                    if let Some(engine) = &browser.engine {
                        engine.suspend();
                    }
                }
                _ => {}
            }
        }
        self.sleep_tabs_over_limit(now, cx);
        if free_memory_bytes().is_some_and(|free| free < LOW_MEMORY_BYTES) {
            self.unload_oldest_hidden_tab(now, cx);
        }
    }

    fn unload_oldest_hidden_tab(&mut self, now: Instant, cx: &mut Context<Self>) {
        let oldest = self
            .browsers
            .iter()
            .filter(|(id, browser)| browser.engine.is_some() && !self.browser_may_show(**id) && !self.browser_is_busy(**id, now))
            .min_by_key(|(_, browser)| browser.hidden_since.unwrap_or(now))
            .map(|(id, _)| *id);
        if let Some(id) = oldest {
            self.unload_browser_tab(id, cx);
        }
    }

    /// Drops the page but keeps the tab and its address; drawing the tab again reloads it.
    pub(super) fn unload_browser_tab(&mut self, id: u32, cx: &mut Context<Self>) {
        let Some(browser) = self.browsers.get_mut(&id) else { return };
        let Some(engine) = browser.engine.take() else { return };
        engine.set_visible(false);
        browser.pending_url = Some(browser.url.clone()).filter(|url| !url.is_empty() && url != "about:blank");
        browser.suspended = false;
        browser.loading = false;
        browser.prompts.clear();
        self.browser_shared.pending_image_drops.extend(browser.snapshot.take());
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::{TabRest, rest_for};
    use std::time::Duration;

    #[test]
    fn hidden_tabs_pause_then_unload_unless_busy() {
        assert_eq!(rest_for(None, false), TabRest::Awake);
        assert_eq!(rest_for(Some(Duration::from_secs(5)), false), TabRest::Awake);
        assert_eq!(rest_for(Some(Duration::from_secs(40)), false), TabRest::Pause);
        assert_eq!(rest_for(Some(Duration::from_secs(700)), false), TabRest::Unload);
        assert_eq!(rest_for(Some(Duration::from_secs(700)), true), TabRest::Awake);
    }
}
