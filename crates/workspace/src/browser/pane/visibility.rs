use super::*;

impl MiraiWindow {
    /// The native windows sit above everything GPUI draws: hide every one that is not in front or when a drawer opens.
    pub(crate) fn sync_browser_visibility(&self) {
        for (id, browser) in &self.browsers {
            if let Some(engine) = &browser.engine {
                if !self.browser_may_show(*id) {
                    engine.set_visible(false);
                }
            }
        }
    }

    pub(crate) fn browser_may_show(&self, id: u32) -> bool {
        self.page == crate::Page::Thread && self.dock.shown_browser_id() == Some(id) && self.drawer.is_none()
    }

    /// Clicks on a WebView never reach gpui, so any gpui click means every page must give up Win32 focus.
    pub(crate) fn take_focus_from_browsers(&self) {
        for browser in self.browsers.values() {
            if let Some(engine) = &browser.engine {
                engine.focus_window();
            }
        }
    }

    /// The browser tab agents and the server notice act on: the one in front, else the last one that was.
    pub(crate) fn current_browser_id(&self) -> Option<u32> {
        let in_front = self.dock.active_tab().filter(|tab| tab.pane == DockPane::Browser).map(|tab| tab.id);
        let last = self.browser_shared.last_active.filter(|id| self.browsers.contains_key(id));
        let first = self.dock.tabs.iter().find(|tab| tab.pane == DockPane::Browser).map(|tab| tab.id);
        in_front.or(last).or(first)
    }

    /// Brings the current browser tab to the front, making one when there is none. Returns its id.
    pub(super) fn show_current_browser(&mut self, cx: &mut Context<Self>) -> u32 {
        let Some(id) = self.current_browser_id() else {
            self.add_dock_pane(DockPane::Browser, cx);
            return self.dock.shown_browser_id().unwrap_or_default();
        };
        if let Some(index) = self.dock.tabs.iter().position(|tab| tab.pane == DockPane::Browser && tab.id == id) {
            self.select_dock_index(index, cx);
        }
        id
    }

    // Toolbar actions

    pub(crate) fn browser_navigate(&mut self, url: String, cx: &mut Context<Self>) -> u32 {
        let id = self.show_current_browser(cx);
        self.navigate_browser_tab(id, url, cx);
        id
    }

    /// Brings tab `id` to the front and loads `url` in it.
    pub(crate) fn browser_navigate_tab(&mut self, id: u32, url: String, cx: &mut Context<Self>) -> u32 {
        self.select_browser_tab(id, cx);
        self.navigate_browser_tab(id, url, cx);
        id
    }

    fn navigate_browser_tab(&mut self, id: u32, url: String, cx: &mut Context<Self>) {
        self.browser_shared.server_url = None;
        if let Some(browser) = self.browsers.get_mut(&id) {
            match &browser.engine {
                Some(engine) => engine.navigate(&url),
                None => browser.pending_url = Some(url),
            }
        }
        cx.notify();
    }

    pub(super) fn browser_go_from_address(&mut self, id: u32, cx: &mut Context<Self>) {
        let Some(address) = self.browsers.get(&id).and_then(|browser| browser.address.clone()) else { return };
        let text = address.read(cx).value().to_string();
        if text.trim().is_empty() {
            return;
        }
        let url = normalize_address(&text);
        if let Some(browser) = self.browsers.get_mut(&id) {
            match &browser.engine {
                Some(engine) => engine.navigate(&url),
                None => browser.pending_url = Some(url),
            }
        }
        self.browser_shared.server_url = None;
        cx.notify();
    }

    pub(crate) fn browser_set_device(&mut self, id: u32, device: Device, cx: &mut Context<Self>) {
        if let Some(browser) = self.browsers.get_mut(&id) {
            browser.device = device;
        }
        cx.notify();
    }

    pub(crate) fn browser_toggle_pick(&mut self, id: u32, cx: &mut Context<Self>) {
        if let Some(browser) = self.browsers.get_mut(&id) {
            browser.picking = !browser.picking;
            if let Some(engine) = &browser.engine {
                engine.set_pick_mode(browser.picking);
            }
        }
        cx.notify();
    }

    pub(crate) fn browser_toggle_reload_on_save(&mut self, cx: &mut Context<Self>) {
        self.browser_shared.reload_on_save = !self.browser_shared.reload_on_save;
        let mut preferences = agent::store::load_preferences();
        preferences.browser_reload_on_save = self.browser_shared.reload_on_save;
        agent::store::save_preferences(&preferences);
        self.refresh_reload_watcher(cx);
        cx.notify();
    }

    pub(crate) fn browser_open_external(&mut self, id: u32, cx: &mut Context<Self>) {
        let Some(browser) = self.browsers.get(&id) else { return };
        let url = browser.engine.as_ref().map(|engine| engine.current_url()).filter(|url| !url.is_empty() && url != "about:blank").unwrap_or_else(|| browser.url.clone());
        if !url.is_empty() {
            cx.open_url(&url);
        }
    }

    pub(crate) fn browser_send_errors_to_chat(&mut self, id: u32, window: &mut Window, cx: &mut Context<Self>) {
        let Some(browser) = self.browsers.get(&id) else { return };
        if browser.errors.is_empty() {
            return;
        }
        let lines: Vec<String> = browser.errors.iter().map(|error| format!("- [{}] {}", error.source, error.text)).collect();
        let text = format!("Errors on {}:\n\n```\n{}\n```\n", browser.url, lines.join("\n"));
        self.put_in_composer(text, window, cx);
    }

    pub(crate) fn browser_dismiss_server(&mut self, cx: &mut Context<Self>) {
        if let Some(url) = self.browser_shared.server_url.take() {
            self.browser_shared.dismissed_servers.insert(url);
        }
        cx.notify();
    }

    // Reload on save
}
