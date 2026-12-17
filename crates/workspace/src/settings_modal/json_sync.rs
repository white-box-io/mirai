//! settings.json: opened from the footer, and watched while the app runs so an edit by hand takes effect.

use super::*;
use agent::user_settings::json_file::{self, SyncResult};

const WATCH_INTERVAL: std::time::Duration = std::time::Duration::from_secs(1);

impl MiraiWindow {
    /// "Open settings.json": makes sure the file exists, closes the modal and opens the file in the editor.
    pub(crate) fn open_settings_json(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let path = json_file::ensure_file();
        self.close_settings_modal(cx);
        self.open_file(path, window, cx);
    }

    /// Reads settings.json now, then again whenever it changes on disk. Also drives git auto fetch.
    pub(crate) fn start_settings_watch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            loop {
                let result = cx.background_executor().spawn(async { json_file::sync_from_file() }).await;
                let alive = this.update(cx, |this, cx| {
                    this.on_settings_file_checked(result, cx);
                    this.autofetch_tick(cx);
                });
                if alive.is_err() {
                    return;
                }
                cx.background_executor().timer(WATCH_INTERVAL).await;
            }
        })
        .detach();
    }

    fn on_settings_file_checked(&mut self, result: SyncResult, cx: &mut Context<Self>) {
        match result {
            SyncResult::Unchanged => {}
            SyncResult::Applied => cx.notify(),
            SyncResult::Invalid(message) => {
                self.hub.read().notice.replace(message);
                cx.notify();
            }
        }
    }
}
