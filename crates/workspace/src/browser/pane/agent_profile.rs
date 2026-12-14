//! Tabs an agent opens use their own WebView2 profile, so agents never see the user's logins.
//! The ⋯ menu switch "Agents use my logins" turns that off.

use gpui_kit::*;

use crate::MiraiWindow;
use crate::dock_tabs::DockPane;

impl MiraiWindow {
    /// An agent's `browser_open` needs a new agent-profile tab unless the user shares their logins
    /// or the agent already works in an agent-profile tab.
    pub(crate) fn agent_open_needs_own_tab(&self, target: Option<u32>) -> bool {
        if agent::store::load_preferences().browser_agents_use_my_logins {
            return false;
        }
        !target.and_then(|id| self.browsers.get(&id)).is_some_and(|browser| browser.agent_profile)
    }

    /// With the shared-logins switch off, an agent command must never act on a tab of the user's profile.
    pub(crate) fn agent_target_is_users_tab(&self, target: Option<u32>) -> bool {
        if agent::store::load_preferences().browser_agents_use_my_logins {
            return false;
        }
        target.and_then(|id| self.browsers.get(&id)).is_some_and(|browser| !browser.agent_profile)
    }

    pub(crate) fn open_agent_tab(&mut self, url: String, cx: &mut Context<Self>) -> u32 {
        self.add_dock_pane(DockPane::Browser, cx);
        let id = self.dock.shown_browser_id().unwrap_or_default();
        if let Some(browser) = self.browsers.get_mut(&id) {
            browser.agent_profile = true;
            browser.pending_url = Some(url);
        }
        cx.notify();
        id
    }

    pub(crate) fn browser_toggle_agents_use_my_logins(&mut self, cx: &mut Context<Self>) {
        let mut preferences = agent::store::load_preferences();
        preferences.browser_agents_use_my_logins = !preferences.browser_agents_use_my_logins;
        agent::store::save_preferences(&preferences);
        cx.notify();
    }
}
