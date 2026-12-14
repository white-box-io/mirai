//! The ⋯ menu's page tools: print or save as PDF, reader mode, and the ad blocker switch.

use gpui_kit::*;

use crate::MiraiWindow;
use crate::browser_engine::{ad_allowlist, ad_block};

impl MiraiWindow {
    pub(crate) fn browser_print(&mut self, id: u32) {
        if let Some(engine) = self.browsers.get(&id).and_then(|browser| browser.engine.as_ref()) {
            engine.print();
        }
    }

    pub(crate) fn browser_toggle_reader(&mut self, id: u32) {
        if let Some(engine) = self.browsers.get(&id).and_then(|browser| browser.engine.as_ref()) {
            engine.toggle_reader();
        }
    }

    pub(crate) fn browser_toggle_ad_block(&mut self, cx: &mut Context<Self>) {
        let blocking = !ad_block::is_blocking();
        ad_block::set_blocking(blocking);
        let mut preferences = agent::store::load_preferences();
        preferences.browser_allow_ads = !blocking;
        agent::store::save_preferences(&preferences);
        cx.notify();
    }

    /// The site (host) of the tab, when it has one.
    pub(crate) fn browser_site(&self, id: u32) -> Option<String> {
        super::site_zoom::zoom_host(&self.browsers.get(&id)?.url)
    }

    /// "Allow ads on this site": flips the saved choice, then reloads so the page loads with or without ads.
    pub(crate) fn browser_toggle_site_ads(&mut self, id: u32, cx: &mut Context<Self>) {
        let Some(host) = self.browser_site(id) else { return };
        ad_allowlist::toggle_site(&host);
        if let Some(engine) = self.browsers.get(&id).and_then(|browser| browser.engine.as_ref()) {
            engine.reload();
        }
        cx.notify();
    }
}

/// Applies the saved ad blocker choice once, when the browser starts.
pub(super) fn apply_saved_ad_block_choice() {
    ad_block::set_blocking(!agent::store::load_preferences().browser_allow_ads);
}
