//! Keeps the project outline (repo map) ready: built in the background when a project becomes active,
//! refreshed after a save. One scan at a time per project; never on the UI thread.

use gpui_kit::*;

use crate::symbol_mentions;
use crate::MiraiWindow;

impl MiraiWindow {
    /// Scans the project in the background unless a scan for it already runs, then refreshes the `@` suggestions.
    pub(crate) fn index_project(&mut self, folder: &str, cx: &mut Context<Self>) {
        if folder.is_empty() || !std::path::Path::new(folder).is_dir() || !symbol_mentions::start_loading(folder) {
            return;
        }
        let folder = folder.to_string();
        let loading = cx.background_spawn(async move { symbol_mentions::load_map(&folder) });
        cx.spawn(async move |this, cx| {
            loading.await;
            this.update(cx, |this, cx| this.update_file_suggestions(cx)).ok();
        })
        .detach();
    }
}
