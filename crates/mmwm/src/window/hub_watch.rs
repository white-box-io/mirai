//! Follows the hub. While a reply streams the hub changes many times a second, so it is read at most once per
//! `READ_GAP`, skipped when nothing on screen moved, and only the regions whose data changed are drawn again.

use std::time::{Duration, Instant};

use gpui_kit::*;
use hub::{HubCall, HubHandle};

use super::MmwmWindow;
use super::nav::Page;
use super::regions::Region;
use crate::data::shown::shown;
use crate::data::snapshot::Snapshot;

const READ_GAP: Duration = Duration::from_millis(120);
/// Ages ("12m") move on their own, so an idle hub is still read this often.
const AGES_FRESH_FOR: Duration = Duration::from_secs(30);

/// The hub state read last.
#[derive(Default)]
pub(super) struct HubRead {
    revision: u64,
    at: Option<Instant>,
}

impl HubRead {
    fn is_current(&self, revision: u64) -> bool {
        self.revision == revision && self.at.is_some_and(|at| at.elapsed() < AGES_FRESH_FOR)
    }
}

pub(super) fn watch_hub(hub: HubHandle, cx: &mut Context<MmwmWindow>) -> Task<()> {
    let mut changes = hub;
    cx.spawn(async move |this, cx| {
        while changes.changed().await {
            let revision = changes.revision();
            let followed = this.update(cx, |this, cx| {
                if !this.hub_read.is_current(revision) {
                    this.refresh_from_hub(cx);
                }
            });
            if followed.is_err() {
                break;
            }
            cx.background_executor().timer(READ_GAP).await;
        }
    })
}

impl MmwmWindow {
    /// Reads what the window shows and draws the regions that changed.
    pub(crate) fn refresh_from_hub(&mut self, cx: &mut Context<Self>) {
        self.leave_deleted_threads(cx);
        let (snapshot, shown_now, revision, folder) = {
            let hub = self.hub.read();
            let folder = self.folder_in(&hub);
            let shown_now = shown(&hub, self.page().thread_id(), &folder, self.home_agent.as_deref());
            (Snapshot::read(&hub, &self.tabs, &self.brought_back), shown_now, hub.revision(), folder)
        };
        self.hub_read = HubRead { revision, at: Some(Instant::now()) };
        let sidebar_changed = !snapshot.same_sidebar(&self.snapshot);
        let list_changed = sidebar_changed || snapshot.needs_you != self.snapshot.needs_you;
        let frame_changed = list_changed || snapshot.tabs != self.snapshot.tabs || shown_now.composer != self.shown.composer;
        let chat_changed = shown_now.chat_stamp != self.shown.chat_stamp;
        let panel_changed = shown_now.panel != self.shown.panel;
        self.snapshot = snapshot;
        self.shown = shown_now;
        self.refresh_branch(&folder, cx);
        if chat_changed {
            self.sync_timeline();
        }
        self.mark_shown_thread_seen();
        if list_changed && self.page() == &Page::History {
            self.refresh_history(cx);
        }
        if sidebar_changed {
            self.redraw(Region::Sidebar, cx);
        }
        if frame_changed {
            self.redraw(Region::Frame, cx);
        }
        if chat_changed || panel_changed || (list_changed && self.page().thread_id().is_none()) {
            self.redraw(Region::Page, cx);
        }
        if panel_changed {
            self.redraw(Region::Panel, cx);
        }
    }

    /// Threads deleted in either window leave the tabs and the page.
    fn leave_deleted_threads(&mut self, cx: &mut Context<Self>) {
        let gone: Vec<String> = {
            let hub = self.hub.read();
            let shown = self.page().thread_id().map(String::from);
            self.tabs.iter().cloned().chain(shown).filter(|thread_id| hub.thread(thread_id).is_none()).collect()
        };
        if gone.is_empty() {
            return;
        }
        self.tabs.retain(|tab| !gone.contains(tab));
        for thread_id in &gone {
            self.nav.forget_thread(thread_id);
            self.brought_back.remove(thread_id);
        }
        let shown = self.page().thread_id().map(String::from);
        self.timeline.show(shown.as_deref());
        cx.notify();
    }

    fn mark_shown_thread_seen(&self) {
        let shown = self.page().thread_id();
        let unread = self.snapshot.tabs.iter().any(|tab| tab.unread && Some(tab.id.as_str()) == shown);
        if self.window_active && unread {
            let thread_id = shown.unwrap_or_default().to_string();
            self.hub.send(HubCall::ThreadSeen { thread_id });
        }
    }

    pub(crate) fn sync_timeline(&mut self) {
        let hub = self.hub.read();
        self.timeline.sync(&hub);
    }
}
