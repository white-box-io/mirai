//! Drawing extension webviews: a canvas measures the pane and the native webview follows its bounds, made the
//! first time it draws. Also the host page's messages (`onmessage`, link clicks, state).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use ext_webview::{Webview, WebviewEvent};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;
use serde_json::{Value, json};

use crate::ExtHost;
use crate::webviews::SlotKind;

/// Per window, the areas Mirai draws above everything this frame (popups, menus, tooltips, dialogs).
pub(crate) type Covers = Rc<RefCell<HashMap<WindowId, Vec<Bounds<Pixels>>>>>;
/// Windows whose webviews all hide this frame (see `ExtHost::set_hidden`).
pub(crate) type HiddenIn = Rc<RefCell<std::collections::HashSet<WindowId>>>;

impl ExtHost {
    /// The window's floating areas this frame, shared by every host. Returns whether they changed, so the window can
    /// redraw and the webviews under them step aside.
    pub fn set_covers(&mut self, window: WindowId, covers: Vec<Bounds<Pixels>>) -> bool {
        let mut all = self.covers.borrow_mut();
        if all.get(&window) == Some(&covers) {
            return false;
        }
        all.insert(window, covers);
        true
    }

    pub fn has_webviews(&self) -> bool {
        self.webviews.slots.iter().any(|slot| slot.webview.is_some())
    }

    /// Hides every webview of `window` while something covers the whole window (the settings, a drawer, a quick
    /// pick, a drag). Panes that still draw under it keep their webviews hidden instead of showing them each paint,
    /// which made them flicker above the settings.
    pub fn set_hidden(&mut self, window: WindowId, hidden: bool) {
        let mut all = self.hidden_in.borrow_mut();
        if hidden {
            all.insert(window);
        } else {
            all.remove(&window);
        }
    }

    fn hidden(&self, window: &Window) -> bool {
        self.hidden_in.borrow().contains(&window.window_handle().window_id())
    }

    /// The body of a webview view in the side bar. Until its extension registered a provider, a short note.
    pub fn render_view_body(&mut self, view_id: &str, view_name: &str, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.ensure_view_resolved(view_id, view_name, cx);
        if !self.hidden(window) {
            self.set_view_visible(view_id, true);
        }
        let Some(handle) = self.webviews.view_slot(view_id).map(|slot| slot.handle.clone()) else {
            let text = if self.linked.is_some() { format!("Loading {view_name}…") } else { "Extensions are not running.".to_string() };
            return note(text, cx);
        };
        self.render_surface(&handle, window, cx)
    }

    /// The body of a webview panel's tab.
    pub fn render_panel_body(&mut self, handle: &str, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if self.webviews.slot(handle).is_none() {
            return note("This view was closed by its extension.".to_string(), cx);
        }
        self.render_surface(handle, window, cx)
    }

    fn render_surface(&mut self, handle: &str, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.ensure_native(handle, window, cx);
        let Some(webview) = self.webviews.slot(handle).and_then(|slot| slot.webview.clone()) else {
            return note("Webviews need the Microsoft Edge WebView2 runtime.".to_string(), cx);
        };
        let covers = self.covers.clone();
        let hidden_in = self.hidden_in.clone();
        let probe = canvas(
            move |bounds, window, _| {
                let id = window.window_handle().window_id();
                if hidden_in.borrow().contains(&id) {
                    webview.borrow().hide();
                    return;
                }
                let covers = covers.borrow();
                webview.borrow().place_under(window, bounds, covers.get(&id).map(Vec::as_slice).unwrap_or_default());
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();
        div().relative().size_full().min_h_0().overflow_hidden().child(probe).into_any_element()
    }

    /// Makes the native webview of `handle` the first time it draws, with the theme, its HTML and queued messages.
    fn ensure_native(&mut self, handle: &str, window: &mut Window, cx: &mut Context<Self>) {
        let dark = cx.theme().mode.is_dark();
        let styles = crate::palette::styles(cx);
        let events = self.page_events.clone();
        let Some(slot) = self.webviews.slot_mut(handle) else { return };
        if slot.webview.is_none() {
            if !ext_webview::supported() {
                return;
            }
            let view_type = match &slot.kind {
                SlotKind::View { view_id } => view_id.clone(),
                SlotKind::Panel { view_type } => view_type.clone(),
            };
            let origin = ext_webview::stable_origin(&view_type, &slot.extension_id);
            let webview = Webview::new(window, &slot.handle, &origin, &slot.extension_id, crate::config::webview_pre_folder(), slot.roots(), events);
            slot.webview = Some(Rc::new(RefCell::new(webview)));
            slot.update_content();
            let queued = std::mem::take(&mut slot.queued);
            if let Some(webview) = &slot.webview {
                for (message, buffers) in queued {
                    webview.borrow_mut().post_message(message, buffers);
                }
            }
        }
        if slot.styled_dark != Some(dark)
            && let Some(webview) = &slot.webview
        {
            webview.borrow_mut().send("styles", styles);
            slot.styled_dark = Some(dark);
        }
    }

    /// The handles of webviews to keep showing; every other one hides. The window calls it each render.
    pub fn keep_showing(&mut self, view_ids: &[String], panel_handles: &[String]) {
        let mut keep: Vec<String> = panel_handles.to_vec();
        let shown_views: Vec<(String, String)> = self
            .webviews
            .slots
            .iter()
            .filter_map(|slot| match &slot.kind {
                SlotKind::View { view_id } => Some((view_id.clone(), slot.handle.clone())),
                SlotKind::Panel { .. } => None,
            })
            .collect();
        for (view_id, handle) in shown_views {
            let shown = view_ids.contains(&view_id);
            if shown {
                keep.push(handle);
            }
            self.set_view_visible(&view_id, shown);
        }
        self.set_panels_visible(panel_handles);
        self.webviews.hide_except(&keep);
    }

    /// mainThreadWebviewPanels.ts `updateWebviewViewStates`: panels hear when their tab shows or goes to the back
    /// (`onDidChangeViewState`, `panel.visible`, `panel.active`). Only one panel tab shows at a time here.
    fn set_panels_visible(&mut self, shown: &[String]) {
        let mut states = serde_json::Map::new();
        for slot in &mut self.webviews.slots {
            if !matches!(slot.kind, SlotKind::Panel { .. }) {
                continue;
            }
            let visible = shown.contains(&slot.handle);
            if slot.visible != visible {
                slot.visible = visible;
                states.insert(slot.handle.clone(), json!({ "active": visible, "visible": visible, "position": 0 }));
            }
        }
        if !states.is_empty() {
            self.send("ExtHostWebviewPanels", "$onDidChangeWebviewPanelViewStates", vec![Value::Object(states)]);
        }
    }

    pub(crate) fn handle_page_event(&mut self, event: WebviewEvent, cx: &mut Context<Self>) {
        if self.webviews.slot(&event.id).is_none() {
            return;
        }
        match event.channel.as_str() {
            "webview-ready" => {
                if let Some(webview) = self.webviews.slot(&event.id).and_then(|slot| slot.webview.clone()) {
                    webview.borrow_mut().did_become_ready();
                }
            }
            "onmessage" => {
                let message = event.data["message"].clone();
                let buffers: Vec<Value> = event.data["buffers"].as_array().into_iter().flatten().map(|buffer| json!({ "$vsbuffer": buffer })).collect();
                let handle = event.id.clone();
                self.send("ExtHostWebviews", "$onMessage", vec![json!(handle), message, json!({ "$withBuffers": buffers })]);
            }
            "do-update-state" => {
                if let Some(slot) = self.webviews.slot_mut(&event.id) {
                    slot.state = event.data.clone();
                }
            }
            // The host page blocks the browser's own undo and redo and leaves them to the workbench, as VS Code does.
            "did-keydown" => {
                let data = &event.data;
                let modifier = data["ctrlKey"] == true || data["metaKey"] == true;
                let key = data["key"].as_str().unwrap_or_default().to_ascii_lowercase();
                let command = match (modifier, key.as_str(), data["shiftKey"] == true) {
                    (true, "z", false) => Some("undo"),
                    (true, "z", true) | (true, "y", _) => Some("redo"),
                    _ => None,
                };
                if let Some(command) = command
                    && let Some(webview) = self.webviews.slot(&event.id).and_then(|slot| slot.webview.clone())
                {
                    webview.borrow_mut().send("execCommand", json!(command));
                }
            }
            "did-click-link" => {
                let uri = event.data["uri"].as_str().or(event.data.as_str()).unwrap_or_default().to_owned();
                self.open_link(&uri, cx);
            }
            "fatal-error" | "no-csp-found" => eprintln!("[extensions] webview {}: {} {}", event.id, event.channel, event.data),
            _ => {}
        }
    }

    /// A link clicked in a webview: web pages open in the browser, `command:` links run the command.
    fn open_link(&mut self, uri: &str, cx: &mut Context<Self>) {
        if let Some(command) = uri.strip_prefix("command:") {
            let (id, args) = command.split_once('?').unwrap_or((command, ""));
            let decoded = ext_webview::uri::percent_decode(args);
            let args = serde_json::from_str::<Value>(&decoded).map(|value| if value.is_array() { value } else { json!([value]) }).unwrap_or(json!([]));
            self.run_command(id, args.as_array().cloned().unwrap_or_default(), cx);
        } else if uri.starts_with("http://") || uri.starts_with("https://") || uri.starts_with("mailto:") {
            cx.open_url(uri);
        }
    }
}

fn note(text: String, cx: &App) -> AnyElement {
    div().size_full().p_3().text_size(ui::kit::tokens::text_ui(cx)).text_color(cx.theme().muted_foreground).child(text).into_any_element()
}
