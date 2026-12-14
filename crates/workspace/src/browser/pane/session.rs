//! Closing the whole Browser keeps its tabs (addresses and pins), like Chrome's last session:
//! opening the Browser again brings them all back, even after a restart.

use gpui_kit::*;

use crate::MiraiWindow;
use crate::dock_tabs::DockPane;
use crate::right_dock::parse_saved_tab;

impl MiraiWindow {
    pub(crate) fn stash_browser_session(&self) {
        let saved: Vec<String> = self.dock.tabs.iter().filter(|tab| tab.pane == DockPane::Browser).map(|tab| self.dock_tab_key(tab)).collect();
        if saved.is_empty() {
            return;
        }
        let mut preferences = agent::store::load_preferences();
        preferences.browser_closed_session = saved;
        agent::store::save_preferences(&preferences);
    }

    /// Brings back the stashed tabs when no browser tab is open. Returns true when it did.
    pub(crate) fn restore_browser_session(&mut self, cx: &mut Context<Self>) -> bool {
        if self.dock.tabs.iter().any(|tab| tab.pane == DockPane::Browser) {
            return false;
        }
        let mut preferences = agent::store::load_preferences();
        let saved = std::mem::take(&mut preferences.browser_closed_session);
        if saved.is_empty() {
            return false;
        }
        agent::store::save_preferences(&preferences);
        let first_index = self.dock.tabs.len();
        for entry in &saved {
            let (_, pinned, url) = parse_saved_tab(entry);
            let mut tab = self.dock.new_tab(DockPane::Browser);
            tab.pinned = pinned;
            self.create_tab_instance(tab, cx);
            if let Some(browser) = self.browsers.get_mut(&tab.id) {
                if !url.is_empty() {
                    browser.pending_url = Some(url.to_string());
                }
            }
            self.dock.tabs.push(tab);
        }
        self.select_dock_index(first_index, cx);
        true
    }
}
