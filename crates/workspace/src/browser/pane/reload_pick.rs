use super::*;

impl MiraiWindow {
    /// Watches the project folder for the current browser tab while "Reload on save" is on and a page is open.
    pub(super) fn refresh_reload_watcher(&mut self, _cx: &mut Context<Self>) {
        let wanted_id = if self.browser_shared.reload_on_save { self.current_browser_id().filter(|id| self.browsers.get(id).is_some_and(|browser| browser.engine.is_some())) } else { None };
        for (id, browser) in self.browsers.iter_mut() {
            if Some(*id) != wanted_id {
                browser.watcher = None;
            }
        }
        let Some(browser) = wanted_id.and_then(|id| self.browsers.get_mut(&id)) else { return };
        let root = PathBuf::from(&self.project_root);
        if browser.watcher.as_ref().is_some_and(|(watched, _)| *watched == root) {
            return;
        }
        let events = browser.events.clone();
        let watcher = notify::recommended_watcher(move |result: notify::Result<notify::Event>| {
            let Ok(event) = result else { return };
            let changes_content = matches!(event.kind, notify::EventKind::Modify(_) | notify::EventKind::Create(_));
            let ignored = event.paths.iter().all(|path| path.components().any(|part| IGNORED_FOLDERS.iter().any(|name| part.as_os_str() == *name)));
            if changes_content && !ignored {
                let _ = events.unbounded_send(BrowserEvent::FileChanged);
            }
        });
        let Ok(mut watcher) = watcher else { return };
        if notify::Watcher::watch(&mut watcher, &root, notify::RecursiveMode::Recursive).is_ok() {
            browser.watcher = Some((root, watcher));
        }
    }

    /// Restarts the 300 ms timer on every change, so a burst of saves reloads once.
    pub(super) fn schedule_reload(&mut self, id: u32, cx: &mut Context<Self>) {
        if !self.browser_shared.reload_on_save || self.current_browser_id() != Some(id) {
            return;
        }
        let Some(browser) = self.browsers.get_mut(&id) else { return };
        let Some(engine) = browser.engine.clone() else { return };
        browser.reload_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(RELOAD_DEBOUNCE).await;
            let _ = this.update(cx, |_, _| engine.reload());
        }));
    }

    // Local servers in terminals

    /// Runs every few seconds; also moves the reload watch when the project or the front browser changed.
    pub(super) fn scan_terminals_for_server(&mut self, cx: &mut Context<Self>) {
        self.refresh_reload_watcher(cx);
        let texts: Vec<String> = self.all_terminal_panels().iter().flat_map(|panel| panel.read(cx).terminal_texts(cx)).collect();
        let latest = texts.iter().flat_map(|text| local_urls_in(text)).filter(|url| !self.browser_shared.dismissed_servers.contains(url)).last();
        let current_url = self.current_browser_id().and_then(|id| self.browsers.get(&id)).map(|browser| browser.url.clone()).unwrap_or_default();
        let already_open = latest.as_deref().is_some_and(|url| current_url.trim_end_matches('/') == url.trim_end_matches('/'));
        if latest != self.browser_shared.server_url && !already_open {
            self.browser_shared.server_url = latest;
            cx.notify();
        }
    }

    // Picking an element

    pub(super) fn on_element_picked(&mut self, id: u32, message: Value) {
        let Some(browser) = self.browsers.get_mut(&id) else { return };
        browser.picking = false;
        let Some(engine) = browser.engine.clone() else { return };
        let events = browser.events.clone();
        let area = message.get("rect").map(area_from);
        engine.screenshot(area, move |png| {
            let work = move |this: &mut MiraiWindow, window: &mut Window, cx: &mut Context<MiraiWindow>| this.finish_pick(message, png, window, cx);
            let _ = events.unbounded_send(BrowserEvent::Run(Box::new(work)));
        });
    }

    pub(super) fn finish_pick(&mut self, picked: Value, png: Result<Vec<u8>, String>, window: &mut Window, cx: &mut Context<Self>) {
        let text_of = |key: &str| picked.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
        let image_path = png.ok().and_then(|bytes| {
            let path = temp_image_path("pick");
            std::fs::write(&path, bytes).ok().map(|_| path)
        });
        let styles = picked
            .get("styles")
            .and_then(Value::as_object)
            .map(|styles| styles.iter().filter_map(|(name, value)| value.as_str().filter(|value| !value.is_empty()).map(|value| format!("{name}: {value}"))).collect::<Vec<_>>().join("; "))
            .unwrap_or_default();
        let rect = picked.get("rect").map(area_from).unwrap_or(Area { x: 0., y: 0., width: 0., height: 0. });
        let mut text = format!(
            "Picked element on {}\n\n```html\n{}\n```\n\nSelector: `{}`\nBox: {:.0} x {:.0} at ({:.0}, {:.0})\nStyles: {}\n",
            text_of("url"),
            text_of("html"),
            text_of("selector"),
            rect.width,
            rect.height,
            rect.x,
            rect.y,
            styles
        );
        if let Some(path) = image_path {
            text.push_str(&format!("Screenshot: @\"{}\"\n", path.display()));
        }
        self.put_in_composer(text, window, cx);
    }

}
