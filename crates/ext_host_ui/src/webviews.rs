//! mainThreadWebviews.ts, mainThreadWebviewPanels.ts and mainThreadWebviewViews.ts: every webview an extension
//! made, by handle. A webview view (side bar) is resolved the first time its container shows; a panel opens as a tab.
//! The native webview itself is made when its pane first draws (it needs the window), see `render.rs`.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;

use ext_webview::{Resource, Webview};
use gpui_kit::*;
use serde_json::{Value, json};
use vscode_exthost::main_thread::UiRequest;
use vscode_exthost::rpc::Arg;

use crate::{ExtHost, ExtHostEvent};

#[derive(Debug, Clone, PartialEq)]
pub enum SlotKind {
    View { view_id: String },
    Panel { view_type: String },
}

pub(crate) struct Slot {
    pub handle: String,
    pub kind: SlotKind,
    pub title: String,
    pub description: Option<String>,
    pub extension_id: String,
    pub html: String,
    pub options: Value,
    /// `vscode.getState()`'s text, kept while the slot lives.
    pub state: Value,
    pub webview: Option<Rc<RefCell<Webview>>>,
    /// Messages posted before the native webview existed.
    pub queued: Vec<(Value, Vec<Value>)>,
    /// What the host last heard about the view's visibility.
    pub visible: bool,
    /// Whether the theme styles sent were the dark ones.
    pub styled_dark: Option<bool>,
}

impl Slot {
    fn new(handle: String, kind: SlotKind, title: String, extension_id: String, options: Value) -> Self {
        Slot { handle, kind, title, description: None, extension_id, html: String::new(), options, state: Value::Null, webview: None, queued: Vec::new(), visible: false, styled_dark: None }
    }

    /// `localResourceRoots` (the host already filled in the extension's folder and the workspace).
    pub fn roots(&self) -> Vec<Resource> {
        self.options["localResourceRoots"].as_array().into_iter().flatten().filter_map(Resource::from_components).collect()
    }

    pub fn update_content(&mut self) {
        let (html, title, options, state) = (self.html.clone(), self.title.clone(), self.options.clone(), self.state.clone());
        if let Some(webview) = &self.webview {
            webview.borrow_mut().set_content(&html, &title, &options, &state);
        }
    }
}

#[derive(Default)]
pub(crate) struct Webviews {
    pub slots: Vec<Slot>,
    /// `$registerWebviewViewProvider`: extension id by view type.
    pub providers: HashMap<String, String>,
    pub serializers: HashSet<String>,
    /// Views whose `onView:` activation was sent.
    pub activated: HashSet<String>,
    next_handle: u64,
}

impl Webviews {
    pub fn slot(&self, handle: &str) -> Option<&Slot> {
        self.slots.iter().find(|slot| slot.handle == handle)
    }

    pub fn slot_mut(&mut self, handle: &str) -> Option<&mut Slot> {
        self.slots.iter_mut().find(|slot| slot.handle == handle)
    }

    pub fn view_slot(&self, view_id: &str) -> Option<&Slot> {
        self.slots.iter().find(|slot| slot.kind == SlotKind::View { view_id: view_id.to_owned() })
    }

    /// The host restarted: every webview is gone.
    pub fn clear_all(&mut self) {
        self.slots.clear();
        self.providers.clear();
        self.serializers.clear();
        self.activated.clear();
    }

    /// Hides every native webview but the ones `keep` names; the window calls it each render.
    pub fn hide_except(&self, keep: &[String]) {
        for slot in &self.slots {
            if !keep.contains(&slot.handle)
                && let Some(webview) = &slot.webview
            {
                webview.borrow().hide();
            }
        }
    }
}

fn json_args(request: &UiRequest) -> Vec<Value> {
    (0..request.args.len()).map(|index| request.json(index)).collect()
}

impl ExtHost {
    pub(crate) fn handle_webview_request(&mut self, request: UiRequest, cx: &mut Context<Self>) {
        let args = json_args(&request);
        let arg = |index: usize| args.get(index).cloned().unwrap_or(Value::Null);
        let handle = arg(0).as_str().unwrap_or_default().to_owned();
        let mut answer = Value::Null;
        match request.method.as_str() {
            "$setHtml" => {
                if let Some(slot) = self.webviews.slot_mut(&handle) {
                    slot.html = arg(1).as_str().unwrap_or_default().to_owned();
                    slot.update_content();
                }
            }
            "$setOptions" => {
                if let Some(slot) = self.webviews.slot_mut(&handle) {
                    slot.options = arg(1);
                    let roots = slot.roots();
                    if let Some(webview) = &slot.webview {
                        webview.borrow().set_local_resource_roots(roots);
                    }
                    slot.update_content();
                }
            }
            "$postMessage" => answer = json!(self.post_to_page(&handle, &request)),
            // `$createWebviewPanel(extension, handle, viewType, initData, showOptions)`: unlike the other calls the
            // handle is the SECOND argument. Taking the first left every panel with an empty handle, so its HTML
            // (`$setHtml` with the real handle) never arrived and panels such as Kilo Code's settings stayed blank.
            "$createWebviewPanel" => {
                let (extension, handle, init) = (arg(0), arg(1).as_str().unwrap_or_default().to_owned(), arg(3));
                let view_type = arg(2).as_str().unwrap_or_default().to_owned();
                let title = init["title"].as_str().unwrap_or_default().to_owned();
                let options = init["webviewOptions"].clone();
                let mut slot = Slot::new(handle.clone(), SlotKind::Panel { view_type }, title, extension_id(&extension), options);
                // extHostWebviewPanels.ts starts a panel visible and active; the window tells it when that changes.
                slot.visible = true;
                self.webviews.slots.retain(|slot| slot.handle != handle);
                self.webviews.slots.push(slot);
                cx.emit(ExtHostEvent::OpenPanel(handle));
            }
            "$disposeWebview" => {
                self.webviews.slots.retain(|slot| slot.handle != handle);
                cx.emit(ExtHostEvent::ClosePanel(handle));
            }
            "$reveal" => cx.emit(ExtHostEvent::OpenPanel(handle)),
            "$setTitle" | "$setWebviewViewTitle" => {
                if let Some(slot) = self.webviews.slot_mut(&handle) {
                    slot.title = arg(1).as_str().unwrap_or_default().to_owned();
                }
                cx.emit(ExtHostEvent::Changed);
            }
            "$setWebviewViewDescription" => {
                if let Some(slot) = self.webviews.slot_mut(&handle) {
                    slot.description = arg(1).as_str().map(str::to_owned);
                }
            }
            "$registerSerializer" => {
                self.webviews.serializers.insert(handle);
            }
            "$unregisterSerializer" => {
                self.webviews.serializers.remove(&handle);
            }
            "$registerWebviewViewProvider" => {
                let view_type = arg(1).as_str().unwrap_or_default().to_owned();
                self.webviews.providers.insert(view_type, extension_id(&arg(0)));
                cx.emit(ExtHostEvent::Changed);
            }
            "$unregisterWebviewViewProvider" => {
                self.webviews.providers.remove(&handle);
            }
            "$show" => {
                let view = self.webviews.slot(&handle).and_then(|slot| match &slot.kind {
                    SlotKind::View { view_id } => Some(view_id.clone()),
                    SlotKind::Panel { .. } => None,
                });
                if let Some(container) = view.and_then(|view_id| self.container_of_view(&view_id)) {
                    cx.emit(ExtHostEvent::RevealContainer(container));
                }
            }
            _ => {}
        }
        self.reply(request.req, answer);
        cx.notify();
    }

    /// `$postMessage(handle, jsonMessage, ...buffers)`: true when the page will get it.
    fn post_to_page(&mut self, handle: &str, request: &UiRequest) -> bool {
        let message = request.json(1);
        let buffers: Vec<Value> = request.args.iter().skip(2).filter_map(|arg| match arg {
            Arg::Buffer(bytes) => Some(Value::String(base64_encode(bytes))),
            _ => None,
        }).collect();
        let Some(slot) = self.webviews.slot_mut(handle) else { return false };
        match &slot.webview {
            Some(webview) => webview.borrow_mut().post_message(message, buffers),
            None => slot.queued.push((message, buffers)),
        }
        true
    }

    /// The container that holds `view_id`.
    pub fn container_of_view(&self, view_id: &str) -> Option<String> {
        self.contributions.containers.iter().find(|container| container.views.iter().any(|view| view.id == view_id)).map(|container| container.id.clone())
    }

    /// webviewViewPane.ts `activate`, then mainThreadWebviewViews.ts `resolve`: the first time a webview view shows,
    /// its extension activates (`onView:<id>`) and, once its provider is registered, fills a new webview.
    pub fn ensure_view_resolved(&mut self, view_id: &str, view_name: &str, cx: &mut Context<Self>) {
        let Some(linked) = self.link() else { return };
        if self.webviews.activated.insert(view_id.to_owned()) {
            linked.handle.activate_by_event(&format!("onView:{view_id}"));
        }
        if self.webviews.view_slot(view_id).is_some() {
            return;
        }
        let Some(extension) = self.webviews.providers.get(view_id).cloned() else { return };
        self.webviews.next_handle += 1;
        let handle = format!("webview-view-{}", self.webviews.next_handle);
        self.webviews.slots.push(Slot::new(handle.clone(), SlotKind::View { view_id: view_id.to_owned() }, view_name.to_owned(), extension, json!({})));
        let args = serde_json::to_vec(&json!([handle, view_id, view_name, Value::Null])).expect("JSON encodes");
        let (_, answer) = linked.handle.call("ExtHostWebviewViews", "$resolveWebviewView", args, std::time::Duration::from_secs(60));
        let view_id = view_id.to_owned();
        // The answer only says the extension is done filling the view; a failure goes to the log.
        cx.background_executor()
            .spawn(async move {
                if let Ok(vscode_exthost::session::CallResult::Err(error)) = answer.recv() {
                    eprintln!("[extensions] resolving view {view_id} failed: {error:?}");
                }
            })
            .detach();
        cx.notify();
    }

    /// Tells the host whether a resolved view's body shows (`onDidChangeVisibility`).
    pub fn set_view_visible(&mut self, view_id: &str, visible: bool) {
        let Some(slot) = self.webviews.slots.iter_mut().find(|slot| slot.kind == SlotKind::View { view_id: view_id.to_owned() }) else { return };
        if slot.visible == visible {
            return;
        }
        slot.visible = visible;
        let handle = slot.handle.clone();
        self.send("ExtHostWebviewViews", "$onDidChangeWebviewViewVisibility", vec![json!(handle), json!(visible)]);
    }

    /// The title of a panel tab.
    pub fn panel_title(&self, handle: &str) -> Option<String> {
        self.webviews.slot(handle).map(|slot| slot.title.clone())
    }

    /// The user closed a panel's tab: the extension hears it (`onDidDispose`).
    pub fn close_panel(&mut self, handle: &str, cx: &mut Context<Self>) {
        if self.webviews.slot(handle).is_none() {
            return;
        }
        self.webviews.slots.retain(|slot| slot.handle != handle);
        self.send("ExtHostWebviewPanels", "$onDidDisposeWebviewPanel", vec![json!(handle)]);
        cx.notify();
    }

    /// Extension folder, for webview icons and resources.
    pub fn extension_folder(&self, extension_id: &str) -> Option<PathBuf> {
        self.extensions.iter().find(|extension| extension.id.eq_ignore_ascii_case(extension_id)).map(|extension| extension.location.clone())
    }
}

/// `IExtensionDescription`-ish `{ id: { value }, location }` or `{ id: "..." }`: the id text.
fn extension_id(extension: &Value) -> String {
    extension["id"]["value"].as_str().or(extension["id"].as_str()).or(extension["identifier"]["value"].as_str()).unwrap_or_default().to_owned()
}

pub(crate) fn base64_encode(bytes: &[u8]) -> String {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD.encode(bytes)
}
