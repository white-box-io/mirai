use super::*;

impl MiraiWindow {
    /// Called once at start: runs the agent command loop and the local server scan.
    pub(crate) fn start_browser(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        super::page_tools::apply_saved_ad_block_choice();
        super::live_tab_limit::apply_saved_max_live_tabs();
        let requests_task = cx.spawn_in(window, async move |this, cx| {
            let Some(mut requests) = browser_bridge::take_requests() else { return };
            while let Some(request) = requests.next().await {
                if this.update_in(cx, |this, window, cx| this.on_browser_request(request, window, cx)).is_err() {
                    break;
                }
            }
        });
        let server_task = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(SERVER_SCAN_EVERY).await;
                if this.update(cx, |this, cx| this.scan_terminals_for_server(cx)).is_err() {
                    break;
                }
            }
        });
        cx.background_executor().spawn(async { crate::browser::screenshots::delete_old_screenshots() }).detach();
        self.browser_shared._tasks.extend([requests_task, server_task]);
        self.start_memory_saver(cx);
    }

    /// Makes the address input and starts the event loop of one browser tab, the first time it is drawn.
    pub(crate) fn ensure_browser_started(&mut self, id: u32, window: &mut Window, cx: &mut Context<Self>) {
        let Some(browser) = self.browsers.get_mut(&id) else { return };
        if browser.address.is_some() {
            return;
        }
        let first_url = browser.pending_url.clone().unwrap_or_default();
        let address = cx.new(|cx| InputState::new(window, cx).placeholder("Search or type a url"));
        if !first_url.is_empty() {
            address.update(cx, |input, cx| input.set_value(first_url, window, cx));
        }
        let address_events = cx.subscribe_in(&address, window, move |this, input, event: &InputEvent, window, cx| match event {
            InputEvent::PressEnter { .. } => {
                this.close_address_suggestions(cx);
                this.browser_go_from_address(id, cx);
            }
            InputEvent::Change if input.read(cx).focus_handle(cx).is_focused(window) => this.on_address_typed(id, cx),
            InputEvent::Focus => cx.notify(),
            InputEvent::Blur => {
                this.close_address_suggestions_soon(cx);
                cx.notify();
            }
            _ => {}
        });
        browser.address = Some(address);
        browser._subscriptions.push(address_events);
        if let Some(receiver) = browser.events_receiver.take() {
            let events_task = cx.spawn_in(window, async move |this, cx| {
                let mut receiver = receiver;
                while let Some(event) = receiver.next().await {
                    if this.update_in(cx, |this, window, cx| this.on_browser_event(id, event, window, cx)).is_err() {
                        break;
                    }
                }
            });
            browser._tasks.push(events_task);
        }
    }

    pub(crate) fn on_browser_event(&mut self, id: u32, event: BrowserEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            BrowserEvent::Message(text) => self.on_page_message(id, &text, cx),
            BrowserEvent::PageLoad { url, finished } => self.on_page_load(id, url, finished, window, cx),
            BrowserEvent::Title(title) => {
                if let Some(browser) = self.browsers.get_mut(&id) {
                    browser.title = title;
                }
                self.remember_title(id);
            }
            BrowserEvent::Favicon(png) => self.on_favicon(id, png),
            BrowserEvent::Audio(playing) => self.on_audio(id, playing),
            BrowserEvent::Shortcut(name) => self.on_browser_shortcut(id, &name, window, cx),
            BrowserEvent::Download(event) => self.on_download(event),
            BrowserEvent::FileChanged => self.schedule_reload(id, cx),
            BrowserEvent::NewTab { url, popup } => self.open_browser_tab(url, popup, window, cx),
            BrowserEvent::CloseRequested => self.close_browser_tab_of(id, cx),
            BrowserEvent::LoadFailed { url, reason } => self.fail_load(id, Some(url), reason),
            BrowserEvent::Crashed { engine_gone } => self.on_page_crashed(id, engine_gone),
            BrowserEvent::StartFailed(message) => self.on_engine_start_failed(id, message),
            BrowserEvent::Prompt(prompt) => self.on_page_prompt(id, prompt, window, cx),
            BrowserEvent::HttpStatus(status) => self.on_http_status(id, status),
            BrowserEvent::FindCount { total, active } => {
                if let Some(browser) = self.browsers.get_mut(&id) {
                    browser.find_count = Some((total, active));
                }
            }
            BrowserEvent::Run(work) => work(self, window, cx),
        }
        cx.notify();
    }

    pub(super) fn open_browser_tab(&mut self, url: String, popup: Option<PopupRequest>, window: &mut Window, cx: &mut Context<Self>) {
        self.add_dock_pane(DockPane::Browser, cx);
        let Some(id) = self.dock.shown_browser_id() else { return };
        if let Some(browser) = self.browsers.get_mut(&id) {
            if popup.is_some() {
                browser.popup = popup;
            } else {
                browser.pending_url = Some(url);
            }
        }
        self.ensure_browser_started(id, window, cx);
    }

    pub(super) fn close_browser_tab_of(&mut self, id: u32, cx: &mut Context<Self>) {
        crate::browser::tools::forget_tab(id);
        let active_threads: std::collections::HashSet<String> = self.hub.read().threads.iter().map(|thread| thread.id.clone()).collect();
        self.browser_shared.agent_tabs.retain(|thread_id, tab_id| *tab_id != id && active_threads.contains(thread_id));
        let position = self.dock.tabs.iter().position(|tab| tab.pane == DockPane::Browser && tab.id == id);
        if let Some(index) = position {
            self.close_dock_tab(index, cx);
        }
    }

    pub(super) fn on_page_load(&mut self, id: u32, url: String, finished: bool, window: &mut Window, cx: &mut Context<Self>) {
        if finished {
            self.on_load_finished(id);
        } else {
            self.on_load_started(id, cx);
        }
        let Some(browser) = self.browsers.get_mut(&id) else { return };
        if !finished {
            browser.errors.clear();
            browser.picking = false;
            browser.title.clear();
        }
        let url_changed = url != browser.url;
        if !finished {
            self.apply_site_zoom(id, &url);
        }
        let Some(browser) = self.browsers.get_mut(&id) else { return };
        if url_changed {
            if let Some(address) = &browser.address {
                address.update(cx, |input, cx| input.set_value(url.clone(), window, cx));
            }
            browser.url = url.clone();
        }
        if finished {
            let mut loaded = json!({ "url": url, "loaded": true });
            if let Some(status) = browser.http_status {
                loaded["status"] = json!(status);
            }
            for waiter in std::mem::take(&mut browser.load_waiters) {
                let _ = waiter.send(Ok(loaded.clone()));
            }
            if url_changed {
                self.save_dock();
            }
            self.remember_visit(id);
        }
    }

    pub(super) fn on_page_message(&mut self, id: u32, text: &str, cx: &mut Context<Self>) {
        let Ok(message) = serde_json::from_str::<Value>(text) else { return };
        match message.get("kind").and_then(Value::as_str) {
            Some("error") => self.record_page_error(id, &message),
            Some("pick-off") => {
                if let Some(browser) = self.browsers.get_mut(&id) {
                    browser.picking = false;
                }
            }
            Some("picked") => self.on_element_picked(id, message),
            Some("translate-texts") => self.on_translate_texts(id, &message, cx),
            Some("tool-copy") => self.on_tool_message(&message, cx),
            Some("tool-colour-capture") => self.on_colour_capture(id),
            _ => {}
        }
    }

    pub(super) fn record_page_error(&mut self, id: u32, message: &Value) {
        let Some(browser) = self.browsers.get_mut(&id) else { return };
        let text = |key: &str| message.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
        let error = PageError { source: text("source"), text: text("text") };
        if browser.errors.last().is_some_and(|last| last.text == error.text && last.source == error.source) {
            return;
        }
        if browser.errors.len() >= MAX_ERRORS {
            browser.errors.remove(0);
        }
        browser.errors.push(error);
    }

    // Engine life

    /// Creates the WebView2 the first time the tab is drawn.
    pub(crate) fn ensure_browser_engine(&mut self, id: u32, window: &mut Window, cx: &mut Context<Self>) {
        let Some(browser) = self.browsers.get_mut(&id) else { return };
        if browser.engine.is_some() || browser.start_error.is_some() {
            return;
        }
        let created = match browser.popup.take() {
            Some(popup) => BrowserEngine::create_popup(window, browser.events.clone(), popup, browser.agent_profile),
            None => BrowserEngine::create(window, browser.events.clone(), browser.agent_profile),
        };
        match created {
            Ok(engine) => {
                let engine = Rc::new(engine);
                if let Some(url) = browser.pending_url.take() {
                    engine.navigate(&normalize_address(&url));
                }
                browser.engine = Some(engine);
                self.refresh_reload_watcher(cx);
            }
            Err(message) => {
                for waiter in std::mem::take(&mut browser.load_waiters) {
                    let _ = waiter.send(Err(message.clone()));
                }
                browser.start_error = Some(message);
            }
        }
    }
}
