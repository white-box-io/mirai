//! Tabs, shortcuts, bookmarks, history, zoom, find in page, sound and downloads of the Browser pane.

use super::library_pages::LibraryPage;
use super::*;
use crate::browser::engine::features::{DownloadEvent, cancel_download};

const ZOOM_STEP: f64 = 0.1;
const MAX_CLOSED: usize = 25;

/// Focuses an input and selects its text, so typing replaces it (like Ctrl+L in a browser).
fn focus_and_select(input: &Entity<InputState>, window: &mut Window, cx: &mut App) {
    input.read(cx).focus_handle(cx).focus(window, cx);
    window.defer(cx, |window, cx| window.dispatch_action(Box::new(gpui_kit::component::input::SelectAll), cx));
}

impl MiraiWindow {
    /// Browser tab ids in the order the strip shows them.
    pub(crate) fn browser_tab_ids(&self) -> Vec<u32> {
        self.dock.tabs.iter().filter(|tab| tab.pane == DockPane::Browser).map(|tab| tab.id).collect()
    }

    pub(crate) fn select_browser_tab(&mut self, id: u32, cx: &mut Context<Self>) {
        if let Some(index) = self.dock.tabs.iter().position(|tab| tab.pane == DockPane::Browser && tab.id == id) {
            self.select_dock_index(index, cx);
        }
    }

    /// A new tab: blank with the address bar focused, or opening `url`.
    pub(crate) fn new_browser_tab(&mut self, url: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.add_dock_pane(DockPane::Browser, cx);
        let Some(id) = self.dock.shown_browser_id() else { return };
        if let (Some(url), Some(browser)) = (url, self.browsers.get_mut(&id)) {
            browser.pending_url = Some(url);
        }
        self.ensure_browser_started(id, window, cx);
        if self.browsers.get(&id).is_some_and(|browser| browser.pending_url.is_none()) {
            self.focus_browser_address(id, window, cx);
        }
    }

    pub(crate) fn close_browser_tab(&mut self, id: u32, cx: &mut Context<Self>) {
        if let Some(url) = self.browsers.get(&id).map(|browser| browser.saved_url()).filter(|url| !url.is_empty()) {
            self.browser_shared.closed_urls.push(url);
            if self.browser_shared.closed_urls.len() > MAX_CLOSED {
                self.browser_shared.closed_urls.remove(0);
            }
        }
        self.close_browser_tab_of(id, cx);
    }

    /// The dock's "Browser" tab: the browser tab that was in front last.
    pub(crate) fn show_last_browser_tab(&mut self, cx: &mut Context<Self>) {
        let ids = self.browser_tab_ids();
        let last = self.browser_shared.last_active.filter(|id| ids.contains(id)).or(ids.first().copied());
        if let Some(id) = last {
            self.select_browser_tab(id, cx);
        }
    }

    pub(crate) fn close_all_browser_tabs(&mut self, cx: &mut Context<Self>) {
        self.stash_browser_session();
        for id in self.browser_tab_ids() {
            self.close_browser_tab(id, cx);
        }
    }

    fn reopen_closed_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(url) = self.browser_shared.closed_urls.pop() {
            self.new_browser_tab(Some(url), window, cx);
        }
    }

    /// Ctrl+Tab and Ctrl+Shift+Tab: the next or previous browser tab, wrapping around.
    fn cycle_browser_tab(&mut self, id: u32, step: isize, cx: &mut Context<Self>) {
        let ids = self.browser_tab_ids();
        let Some(position) = ids.iter().position(|tab_id| *tab_id == id) else { return };
        let next = (position as isize + step).rem_euclid(ids.len() as isize) as usize;
        self.select_browser_tab(ids[next], cx);
    }

    pub(crate) fn focus_browser_address(&mut self, id: u32, window: &mut Window, cx: &mut Context<Self>) {
        let Some(browser) = self.browsers.get(&id) else { return };
        if let Some(engine) = &browser.engine {
            engine.focus_window();
        }
        if let Some(address) = browser.address.clone() {
            focus_and_select(&address, window, cx);
        }
    }

    pub(crate) fn browser_toggle_bookmark(&mut self, id: u32, cx: &mut Context<Self>) {
        let Some(browser) = self.browsers.get(&id) else { return };
        let (url, title) = (browser.saved_url(), browser.title.clone());
        self.browser_shared.library.toggle_bookmark(&url, &title);
        cx.notify();
    }

    pub(crate) fn browser_toggle_mute(&mut self, id: u32, cx: &mut Context<Self>) {
        let Some(browser) = self.browsers.get_mut(&id) else { return };
        browser.muted = !browser.muted;
        if let Some(engine) = &browser.engine {
            engine.set_muted(browser.muted);
        }
        cx.notify();
    }

    pub(crate) fn open_find_bar(&mut self, id: u32, window: &mut Window, cx: &mut Context<Self>) {
        let Some(browser) = self.browsers.get_mut(&id) else { return };
        if let Some(engine) = &browser.engine {
            engine.focus_window();
        }
        let find = match &browser.find {
            Some(find) => find.clone(),
            None => {
                let find = cx.new(|cx| InputState::new(window, cx).placeholder("Find in page"));
                let subscription = cx.subscribe_in(&find, window, move |this, input, event: &InputEvent, _, cx| match event {
                    InputEvent::PressEnter { shift, .. } => this.browser_find(id, &input.read(cx).value().to_string(), *shift, true),
                    InputEvent::Change => this.browser_find(id, &input.read(cx).value().to_string(), false, false),
                    _ => {}
                });
                browser._subscriptions.push(subscription);
                browser.find = Some(find.clone());
                find
            }
        };
        focus_and_select(&find, window, cx);
        cx.notify();
    }

    pub(crate) fn close_find_bar(&mut self, id: u32, cx: &mut Context<Self>) {
        if let Some(browser) = self.browsers.get_mut(&id) {
            browser.find = None;
            browser.find_count = None;
            if let Some(engine) = &browser.engine {
                engine.find_stop();
                engine.run_script("window.getSelection()?.removeAllRanges()");
            }
        }
        cx.notify();
    }

    /// Typing starts a new search; Enter (`next_match`) moves to the next or previous match.
    /// Uses WebView2's Find (with match counts); the page's own find when WebView2 is too old.
    fn browser_find(&mut self, id: u32, text: &str, backwards: bool, next_match: bool) {
        let Some(browser) = self.browsers.get_mut(&id) else { return };
        let Some(engine) = browser.engine.clone() else { return };
        if text.is_empty() {
            browser.find_count = None;
            engine.find_stop();
            return;
        }
        let used_native = if next_match { engine.find_next(backwards) } else { engine.find_start(text) };
        if used_native {
            return;
        }
        let query = serde_json::to_string(text).unwrap_or_default();
        engine.run_script(&format!("window.find({query}, false, {backwards}, true)"));
    }

    pub(crate) fn on_browser_shortcut(&mut self, id: u32, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let engine = self.browsers.get(&id).and_then(|browser| browser.engine.clone());
        match name {
            "ctrl+t" => self.new_browser_tab(None, window, cx),
            "ctrl+w" => self.close_browser_tab(id, cx),
            "ctrl+shift+t" => self.reopen_closed_tab(window, cx),
            "ctrl+tab" => self.cycle_browser_tab(id, 1, cx),
            "ctrl+shift+tab" => self.cycle_browser_tab(id, -1, cx),
            "ctrl+l" => self.focus_browser_address(id, window, cx),
            "ctrl+f" => self.open_find_bar(id, window, cx),
            "ctrl+d" => self.browser_toggle_bookmark(id, cx),
            "ctrl+plus" => self.browser_zoom(id, Some(ZOOM_STEP), cx),
            "ctrl+minus" => self.browser_zoom(id, Some(-ZOOM_STEP), cx),
            "ctrl+0" => self.browser_zoom(id, None, cx),
            "ctrl+h" => self.open_library_page(LibraryPage::History, window, cx),
            "ctrl+j" => self.open_library_page(LibraryPage::Downloads, window, cx),
            "ctrl+p" => engine.iter().for_each(|engine| engine.print()),
            "alt+left" => engine.iter().for_each(|engine| {
                engine.go_back_native();
            }),
            "alt+right" => engine.iter().for_each(|engine| {
                engine.go_forward_native();
            }),
            "ctrl+r" | "f5" => engine.iter().for_each(|engine| engine.reload()),
            "f12" => engine.iter().for_each(|engine| engine.open_devtools()),
            _ => {}
        }
    }

    pub(super) fn on_favicon(&mut self, id: u32, png: Vec<u8>) {
        let Some(browser) = self.browsers.get_mut(&id) else { return };
        self.browser_shared.sites.save_icon(&browser.saved_url(), &png);
        browser.favicon = (!png.is_empty()).then(|| Arc::new(Image::from_bytes(ImageFormat::Png, png)));
    }

    pub(super) fn on_audio(&mut self, id: u32, playing: bool) {
        if let Some(browser) = self.browsers.get_mut(&id) {
            browser.playing_audio = playing;
        }
    }

    pub(super) fn remember_visit(&mut self, id: u32) {
        let Some(browser) = self.browsers.get(&id) else { return };
        let (url, title) = (browser.saved_url(), browser.title.clone());
        self.browser_shared.library.remember_visit(&url, &title);
    }

    pub(super) fn remember_title(&mut self, id: u32) {
        let Some(browser) = self.browsers.get(&id) else { return };
        let (url, title) = (browser.saved_url(), browser.title.clone());
        self.browser_shared.library.set_title(&url, &title);
    }

    pub(super) fn on_download(&mut self, event: DownloadEvent) {
        let downloads = &mut self.browser_shared.downloads;
        match event {
            DownloadEvent::Started { key, url, path, total } => downloads.insert(0, Download { key, url, path, received: 0, total, finished: None, paused: false, interrupted: false }),
            DownloadEvent::Progress { key, received } => downloads.iter_mut().filter(|download| download.key == key).for_each(|download| download.received = received),
            DownloadEvent::Finished { key, succeeded } => downloads.iter_mut().filter(|download| download.key == key).for_each(|download| {
                download.finished = Some(succeeded);
                download.paused = false;
                download.interrupted = false;
            }),
            DownloadEvent::Interrupted { key, paused } => downloads.iter_mut().filter(|download| download.key == key).for_each(|download| {
                download.paused = paused;
                download.interrupted = !paused;
            }),
            DownloadEvent::Running { key, paused } => downloads.iter_mut().filter(|download| download.key == key).for_each(|download| {
                download.paused = paused;
                download.interrupted = false;
            }),
        }
    }

    pub(crate) fn browser_cancel_download(&mut self, key: u64, cx: &mut Context<Self>) {
        cancel_download(key);
        cx.notify();
    }

    pub(crate) fn browser_clear_downloads(&mut self, cx: &mut Context<Self>) {
        self.browser_shared.downloads.retain(|download| download.finished.is_none());
        cx.notify();
    }
}
