//! Follows the hub: a change (a turn's output, a new thread, a quota read) rebuilds the snapshot and redraws.
//! While a reply streams the hub changes many times a second; the rebuild walks every thread, so it runs at most
//! once per `REBUILD_GAP` and the changes in between are taken together (the hub's change signal keeps only the latest).

use std::time::Duration;

use gpui_kit::*;
use hub::HubHandle;

use super::MmwmWindow;
use super::nav::Page;
use crate::data::snapshot::Snapshot;

const REBUILD_GAP: Duration = Duration::from_millis(120);

pub(super) fn watch_hub(hub: HubHandle, cx: &mut Context<MmwmWindow>) -> Task<()> {
    let mut changes = hub;
    cx.spawn(async move |this, cx| {
        while changes.changed().await {
            if this.update(cx, |this, cx| this.on_hub_changed(cx)).is_err() {
                break;
            }
            cx.background_executor().timer(REBUILD_GAP).await;
        }
    })
}

impl MmwmWindow {
    fn on_hub_changed(&mut self, cx: &mut Context<Self>) {
        let gone_thread = {
            let hub = self.hub.read();
            self.snapshot = Snapshot::read(&hub);
            self.tabs.retain(|thread_id| hub.thread(thread_id).is_some());
            let shown = self.nav.current().thread_id().map(String::from);
            self.unread = super::unread::unread_threads(&hub, &mut self.seen_turns, shown.as_deref());
            match self.page() {
                Page::Thread(thread_id) if hub.thread(thread_id).is_none() => Some(thread_id.clone()),
                _ => None,
            }
        };
        if let Some(thread_id) = gone_thread {
            self.nav.forget_thread(&thread_id);
            let shown = self.page().thread_id().map(String::from);
            self.timeline.show(shown.as_deref());
        }
        self.sync_timeline();
        cx.notify();
    }
}
