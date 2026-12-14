//! The Browser pane's engine: one WebView2 as a child of Mirai's window, started without blocking.
//! Page scripts talk back with `window.ipc.postMessage`; the DevTools protocol gives screenshots and results.
//! Windows answers the start-up requests later through callbacks on the UI thread. They never touch GPUI.

use std::cell::RefCell;
use std::rc::Rc;

use futures::channel::mpsc::UnboundedSender;
use gpui_kit::Window;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use serde_json::{Value, json};
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{
    AddScriptToExecuteOnDocumentCreatedCompletedHandler, CallDevToolsProtocolMethodCompletedHandler, CreateCoreWebView2ControllerCompletedHandler,
    CreateCoreWebView2EnvironmentCompletedHandler, DevToolsProtocolEventReceivedEventHandler, NavigationCompletedEventHandler, NavigationStartingEventHandler,
    NewWindowRequestedEventHandler, ProcessFailedEventHandler, WebMessageReceivedEventHandler, WindowCloseRequestedEventHandler, take_pwstr,
};
use windows::Win32::Foundation::{HWND, RECT};
use windows::core::{HSTRING, Interface as _, PCWSTR, PWSTR};

use super::PAGE_SCRIPT;

pub(crate) mod ad_allowlist;
pub(crate) mod ad_block;
pub(crate) mod features;
pub(crate) mod page_dialogs;
mod page_settings;
mod page_tools;
mod popup;
mod safe_calls;
pub(crate) mod saved_passwords;

pub(crate) use page_dialogs::PagePrompt;
pub(crate) use popup::PopupRequest;
const IPC_SHIM: &str = "window.ipc = { postMessage: message => window.chrome.webview.postMessage(message) };\n";
const DEFAULT_DPI: f32 = 96.;

/// What the page or the engine tells the window.
pub(crate) enum BrowserEvent {
    /// A JSON message from the page script.
    Message(String),
    PageLoad { url: String, finished: bool },
    /// The page title, after a load finished.
    Title(String),
    /// A project file changed on disk.
    FileChanged,
    /// The page asked for a new window; open it as a new Browser tab.
    /// With `popup`, the new tab's WebView becomes the page's real popup window (keeps `window.opener`).
    NewTab { url: String, popup: Option<PopupRequest> },
    /// The page called `window.close()`.
    CloseRequested,
    /// A load ended without a page; `reason` is for people.
    LoadFailed { url: String, reason: String },
    /// The page process died. `engine_gone` means the whole WebView2 must be made again.
    Crashed { engine_gone: bool },
    /// WebView2 failed to start after `create` returned; `0` is the error text.
    StartFailed(String),
    /// The site icon as PNG bytes (empty when the page has none).
    Favicon(Vec<u8>),
    /// The page started or stopped playing sound.
    Audio(bool),
    /// A browser shortcut pressed while the page had focus, e.g. "ctrl+t".
    Shortcut(String),
    Download(features::DownloadEvent),
    /// A page asks the person something (a dialog, a login, camera access).
    Prompt(PagePrompt),
    /// The main page answered with an HTTP error (400 and up).
    HttpStatus(u16),
    /// Find in page: matches found and the one shown (1-based; 0 = none).
    FindCount { total: i32, active: i32 },
    /// Work to run on the window, for callbacks that finish outside the UI update.
    Run(Box<dyn FnOnce(&mut crate::MiraiWindow, &mut Window, &mut gpui_kit::Context<crate::MiraiWindow>) + Send>),
}

/// Position and size in logical window pixels.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Area {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// The WebView2 pieces that exist once Windows finished starting it, plus what to apply when that happens.
#[derive(Default)]
struct EngineState {
    environment: Option<ICoreWebView2Environment>,
    popup: Option<PopupRequest>,
    controller: Option<ICoreWebView2Controller>,
    webview: Option<ICoreWebView2>,
    window_handle: isize,
    owner: u64,
    /// The person's profile (not the agent's): password saving and remembered site permissions apply.
    user_profile: bool,
    area: Option<Area>,
    applied_scale: f32,
    visible: bool,
    pending_url: Option<String>,
    pending_scripts: Vec<String>,
    screencast: Option<(ICoreWebView2DevToolsProtocolEventReceiver, i64)>,
    find_handlers_added: bool,
    events: Option<UnboundedSender<BrowserEvent>>,
}

pub(crate) struct BrowserEngine {
    state: Rc<RefCell<EngineState>>,
    /// Names this engine's downloads, so closing the tab can cancel them.
    owner: u64,
}

fn user_data_folder(agent_profile: bool) -> std::path::PathBuf {
    if agent_profile {
        return paths::mirai_dir().join("browser").join("agent-profile");
    }
    paths::mirai_dir().join("webview")
}

fn parent_window_handle(window: &Window) -> Result<isize, String> {
    let handle = HasWindowHandle::window_handle(window).map_err(|error| format!("no window handle: {error}"))?;
    match handle.as_raw() {
        RawWindowHandle::Win32(win32) => Ok(win32.hwnd.get()),
        _ => Err("the window is not a Win32 window".to_string()),
    }
}

fn to_hwnd(handle: isize) -> HWND {
    HWND(handle as *mut core::ffi::c_void)
}

fn window_scale(window_handle: isize) -> f32 {
    let dpi = unsafe { windows_sys::Win32::UI::HiDpi::GetDpiForWindow(window_handle as _) };
    if dpi == 0 { 1. } else { dpi as f32 / DEFAULT_DPI }
}

fn physical_rect(area: Area, scale: f32) -> RECT {
    let left = (area.x * scale).round() as i32;
    let top = (area.y * scale).round() as i32;
    RECT { left, top, right: left + (area.width.max(1.) * scale).round() as i32, bottom: top + (area.height.max(1.) * scale).round() as i32 }
}

fn apply_area(state: &mut EngineState) {
    let (Some(controller), Some(area)) = (&state.controller, state.area) else { return };
    let scale = window_scale(state.window_handle);
    let _ = unsafe { controller.SetBounds(physical_rect(area, scale)) };
    state.applied_scale = scale;
}

/// True when the window's DPI scale differs from the one the bounds were last set with.
fn scale_changed(applied_scale: f32, current_scale: f32) -> bool {
    (applied_scale - current_scale).abs() > f32::EPSILON
}

fn apply_visible(state: &EngineState) {
    let (Some(controller), Some(webview)) = (&state.controller, &state.webview) else { return };
    let _ = unsafe { controller.SetIsVisible(state.visible) };
    let level = COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL(if state.visible { 0 } else { 1 });
    if let Ok(webview) = webview.cast::<ICoreWebView2_19>() {
        let _ = unsafe { webview.SetMemoryUsageTargetLevel(level) };
    }
}

fn run_script_now(webview: &ICoreWebView2, script: &str) {
    safe_calls::run_script_logged(webview, script);
}

fn apply_pending(state: &mut EngineState) {
    apply_area(state);
    apply_visible(state);
    let Some(webview) = state.webview.clone() else { return };
    if let Some(url) = state.pending_url.take() {
        safe_calls::navigate_or_report(&webview, &url, state.events.as_ref());
    }
    for script in state.pending_scripts.drain(..) {
        run_script_now(&webview, &script);
    }
}

fn webview_url(webview: &ICoreWebView2) -> String {
    let mut url = PWSTR::null();
    match unsafe { webview.Source(&mut url) } {
        Ok(()) => take_pwstr(url),
        Err(_) => String::new(),
    }
}

fn webview_title(webview: &ICoreWebView2) -> String {
    let mut title = PWSTR::null();
    match unsafe { webview.DocumentTitle(&mut title) } {
        Ok(()) => take_pwstr(title),
        Err(_) => String::new(),
    }
}

/// None when the load worked or was cancelled (a new load or Stop); otherwise why it failed.
fn load_failure_reason(args: &ICoreWebView2NavigationCompletedEventArgs, url: &str) -> Option<String> {
    let mut succeeded = windows::core::BOOL::default();
    unsafe { args.IsSuccess(&mut succeeded).ok()? };
    if succeeded.as_bool() {
        return None;
    }
    let mut status = COREWEBVIEW2_WEB_ERROR_STATUS::default();
    unsafe { args.WebErrorStatus(&mut status).ok()? };
    let reason = match status.0 {
        // Cancelled, or aborted: sites abort their own load when they redirect or start a new one.
        9 | 14 => return None,
        1..=5 => "The site's security certificate is not valid, so Mirai blocked it.",
        6 | 12 => "Could not connect. The server may be down, or nothing is running on that port.",
        7 => "The server took too long to answer.",
        10 | 11 => "The connection was lost.",
        13 => "This address was not found. Check the spelling.",
        15 => "The site redirected too many times.",
        17 | 18 => "The site asked for a login this browser cannot give.",
        _ => return Some(unknown_failure_reason(url, http_error_status(args))),
    };
    Some(reason.to_string())
}

fn unknown_failure_reason(url: &str, http_status: Option<u16>) -> String {
    if let Some(code) = http_status {
        return format!("The server answered {code} ({}).", http_status_reason(code));
    }
    if url.starts_with("file:") {
        return "The page could not be opened. For a file, check that the path exists.".to_string();
    }
    "Mirai couldn't reach the site. Check the address or your connection.".to_string()
}

fn http_status_reason(code: u16) -> &'static str {
    match code {
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        408 => "Request Timeout",
        410 => "Gone",
        429 => "Too Many Requests",
        500 => "Internal Server Error",
        501 => "Not Implemented",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        504 => "Gateway Timeout",
        400..=499 => "Client Error",
        _ => "Server Error",
    }
}

/// The HTTP status of a finished main-page load when it is an error (400 and up).
fn http_error_status(args: &ICoreWebView2NavigationCompletedEventArgs) -> Option<u16> {
    let args2 = args.cast::<ICoreWebView2NavigationCompletedEventArgs2>().ok()?;
    let mut status = 0i32;
    unsafe { args2.HttpStatusCode(&mut status).ok()? };
    (status >= 400).then_some(status as u16)
}

fn add_page_handlers(webview: &ICoreWebView2, events: &UnboundedSender<BrowserEvent>, state: &Rc<RefCell<EngineState>>) -> windows::core::Result<()> {
    let mut token = 0i64;
    let message_events = events.clone();
    let on_message = WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else { return Ok(()) };
        let mut message = PWSTR::null();
        unsafe { args.TryGetWebMessageAsString(&mut message)? };
        let _ = message_events.unbounded_send(BrowserEvent::Message(take_pwstr(message)));
        Ok(())
    }));
    let started_events = events.clone();
    let on_started = NavigationStartingEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else { return Ok(()) };
        let mut uri = PWSTR::null();
        unsafe { args.Uri(&mut uri)? };
        let _ = started_events.unbounded_send(BrowserEvent::PageLoad { url: take_pwstr(uri), finished: false });
        Ok(())
    }));
    let finished_events = events.clone();
    let on_finished = NavigationCompletedEventHandler::create(Box::new(move |webview, args| {
        let Some(webview) = webview else { return Ok(()) };
        if let Some(status) = args.as_ref().and_then(http_error_status) {
            let _ = finished_events.unbounded_send(BrowserEvent::HttpStatus(status));
        }
        let failed_url = webview_url(&webview);
        if let Some(reason) = args.as_ref().and_then(|args| load_failure_reason(args, &failed_url)) {
            let _ = finished_events.unbounded_send(BrowserEvent::LoadFailed { url: failed_url, reason });
        }
        let _ = finished_events.unbounded_send(BrowserEvent::PageLoad { url: webview_url(&webview), finished: true });
        let _ = finished_events.unbounded_send(BrowserEvent::Title(webview_title(&webview)));
        Ok(())
    }));
    let new_tab_events = events.clone();
    let new_window_state = state.clone();
    let on_new_window = NewWindowRequestedEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else { return Ok(()) };
        let mut uri = PWSTR::null();
        unsafe { args.Uri(&mut uri)? };
        let url = take_pwstr(uri);
        let mut user_initiated = windows::core::BOOL::default();
        unsafe { args.IsUserInitiated(&mut user_initiated)? };
        if !user_initiated.as_bool() {
            unsafe { args.SetHandled(true)? };
            return Ok(());
        }
        let environment = new_window_state.borrow().environment.clone();
        let popup = match environment {
            Some(environment) => Some(PopupRequest::new(args.clone(), unsafe { args.GetDeferral()? }, environment)),
            None => {
                unsafe { args.SetHandled(true)? };
                None
            }
        };
        let _ = new_tab_events.unbounded_send(BrowserEvent::NewTab { url, popup });
        Ok(())
    }));
    let close_events = events.clone();
    let on_close = WindowCloseRequestedEventHandler::create(Box::new(move |_, _| {
        let _ = close_events.unbounded_send(BrowserEvent::CloseRequested);
        Ok(())
    }));
    let crash_events = events.clone();
    let on_crash = ProcessFailedEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else { return Ok(()) };
        let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
        unsafe { args.ProcessFailedKind(&mut kind)? };
        let page_died = kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED || kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE;
        let engine_gone = kind == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED;
        if page_died || engine_gone {
            let _ = crash_events.unbounded_send(BrowserEvent::Crashed { engine_gone });
        }
        Ok(())
    }));
    unsafe {
        webview.add_ProcessFailed(&on_crash, &mut token)?;
        webview.add_WebMessageReceived(&on_message, &mut token)?;
        webview.add_NavigationStarting(&on_started, &mut token)?;
        webview.add_NavigationCompleted(&on_finished, &mut token)?;
        webview.add_NewWindowRequested(&on_new_window, &mut token)?;
        webview.add_WindowCloseRequested(&on_close, &mut token)?;
    }
    let user_profile = state.borrow().user_profile;
    page_dialogs::add_page_dialog_handlers(webview, events, user_profile);
    if user_profile {
        saved_passwords::apply(webview, saved_passwords::passwords_wanted());
    }
    Ok(())
}

fn on_controller_ready(state: &Rc<RefCell<EngineState>>, events: &UnboundedSender<BrowserEvent>, controller: ICoreWebView2Controller) -> windows::core::Result<()> {
    let webview = unsafe { controller.CoreWebView2()? };
    let script = HSTRING::from(format!("{IPC_SHIM}{PAGE_SCRIPT}"));
    let script_added = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(|_, _| Ok(())));
    unsafe { webview.AddScriptToExecuteOnDocumentCreated(&script, &script_added)? };
    add_page_handlers(&webview, events, state)?;
    let owner = state.borrow().owner;
    features::add_feature_handlers(&controller, &webview, events, owner);
    let popup = state.borrow_mut().popup.take();
    if let Some(popup) = popup {
        popup.attach(&webview)?;
    }
    let mut state = state.borrow_mut();
    state.controller = Some(controller);
    state.webview = Some(webview);
    apply_pending(&mut state);
    drop(state);
    features::close_deferred_engines();
    Ok(())
}

fn on_environment_ready(state: Rc<RefCell<EngineState>>, events: UnboundedSender<BrowserEvent>, environment: ICoreWebView2Environment) -> windows::core::Result<()> {
    let window_handle = {
        let mut state = state.borrow_mut();
        state.environment = Some(environment.clone());
        state.window_handle
    };
    let handler = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |result, controller| {
        let outcome = result.and_then(|()| match controller {
            Some(controller) => on_controller_ready(&state, &events, controller),
            None => Ok(()),
        });
        outcome.inspect_err(|error| report_start_failure(&events, "WebView2 setup failed", error))
    }));
    unsafe { environment.CreateCoreWebView2Controller(to_hwnd(window_handle), &handler) }
}

/// Logs the failure and tells the pane, so it shows the error and answers waiting agents at once.
fn report_start_failure(events: &UnboundedSender<BrowserEvent>, what: &str, error: &windows::core::Error) {
    eprintln!("browser: {what}: {error}");
    let _ = events.unbounded_send(BrowserEvent::StartFailed(format!("{what}: {error}")));
}

fn start_environment(state: Rc<RefCell<EngineState>>, events: UnboundedSender<BrowserEvent>, agent_profile: bool) -> windows::core::Result<()> {
    let handler = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |result, environment| {
        let failure_events = events.clone();
        let outcome = result.and_then(|()| match environment {
            Some(environment) => on_environment_ready(state, events, environment),
            None => Ok(()),
        });
        outcome.inspect_err(|error| report_start_failure(&failure_events, "WebView2 could not start", error))
    }));
    let data_folder = HSTRING::from(user_data_folder(agent_profile).to_string_lossy().as_ref());
    unsafe { CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &data_folder, None::<&ICoreWebView2EnvironmentOptions>, &handler) }
}

impl BrowserEngine {
    pub(crate) fn create(window: &Window, events: UnboundedSender<BrowserEvent>, agent_profile: bool) -> Result<Self, String> {
        let window_handle = parent_window_handle(window)?;
        let owner = features::next_owner_id();
        let state = Rc::new(RefCell::new(EngineState { window_handle, owner, user_profile: !agent_profile, events: Some(events.clone()), ..EngineState::default() }));
        start_environment(state.clone(), events, agent_profile).map_err(|error| format!("WebView2 could not start: {error}"))?;
        Ok(Self { state, owner })
    }

    /// A tab that becomes the popup the page asked for, in the same WebView2 environment as the opener.
    pub(crate) fn create_popup(window: &Window, events: UnboundedSender<BrowserEvent>, popup: PopupRequest, agent_profile: bool) -> Result<Self, String> {
        let window_handle = parent_window_handle(window)?;
        let environment = popup.environment.clone();
        let owner = features::next_owner_id();
        let state = Rc::new(RefCell::new(EngineState { window_handle, owner, user_profile: !agent_profile, popup: Some(popup), events: Some(events.clone()), ..EngineState::default() }));
        on_environment_ready(state.clone(), events, environment).map_err(|error| format!("WebView2 popup could not start: {error}"))?;
        Ok(Self { state, owner })
    }

    pub(crate) fn set_area(&self, area: Area) {
        features::close_deferred_engines();
        let mut state = self.state.borrow_mut();
        if state.area == Some(area) && !scale_changed(state.applied_scale, window_scale(state.window_handle)) {
            return;
        }
        state.area = Some(area);
        apply_area(&mut state);
    }

    pub(crate) fn area(&self) -> Option<Area> {
        self.state.borrow().area
    }

    pub(crate) fn set_visible(&self, visible: bool) {
        let mut state = self.state.borrow_mut();
        if state.visible == visible {
            return;
        }
        state.visible = visible;
        apply_visible(&state);
        if !visible {
            let _ = unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus(state.window_handle as _) };
        }
    }

    pub(crate) fn navigate(&self, url: &str) {
        let mut state = self.state.borrow_mut();
        match &state.webview {
            Some(webview) => safe_calls::navigate_or_report(webview, url, state.events.as_ref()),
            None => state.pending_url = Some(url.to_string()),
        }
    }

    pub(crate) fn reload(&self) {
        if let Some(webview) = &self.state.borrow().webview {
            let _ = unsafe { webview.Reload() };
        }
    }

    pub(crate) fn stop(&self) {
        if let Some(webview) = &self.state.borrow().webview {
            let _ = unsafe { webview.Stop() };
        }
    }

    pub(crate) fn go_back(&self) {
        self.run_script("history.back()");
    }

    pub(crate) fn go_forward(&self) {
        self.run_script("history.forward()");
    }

    pub(crate) fn current_url(&self) -> String {
        let state = self.state.borrow();
        match &state.webview {
            Some(webview) => webview_url(webview),
            None => state.pending_url.clone().unwrap_or_default(),
        }
    }

    pub(crate) fn focus_window(&self) {
        let window_handle = self.state.borrow().window_handle;
        let _ = unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus(window_handle as _) };
    }

    pub(crate) fn run_script(&self, script: &str) {
        let mut state = self.state.borrow_mut();
        match &state.webview {
            Some(webview) => run_script_now(webview, script),
            None => state.pending_scripts.push(script.to_string()),
        }
    }

    pub(crate) fn set_pick_mode(&self, on: bool) {
        self.run_script(&format!("window.__mirai && window.__mirai.pick({on})"));
    }

    /// Runs JavaScript with the DevTools protocol, so promises are awaited. `done` gets the value as JSON.
    pub(crate) fn evaluate(&self, expression: &str, done: impl FnOnce(Result<Value, String>) + 'static) {
        let params = json!({ "expression": expression, "awaitPromise": true, "returnByValue": true });
        self.devtools_call("Runtime.evaluate", params, move |reply| {
            done(reply.and_then(|reply| evaluation_value(&reply)));
        });
    }

    /// A PNG of the page, or of `area` (page coordinates in CSS pixels) when given.
    pub(crate) fn screenshot(&self, area: Option<Area>, done: impl FnOnce(Result<Vec<u8>, String>) + 'static) {
        let mut params = json!({ "format": "png", "fromSurface": true });
        if let Some(area) = area {
            params["clip"] = json!({ "x": area.x, "y": area.y, "width": area.width.max(1.), "height": area.height.max(1.), "scale": 1 });
        }
        self.devtools_call("Page.captureScreenshot", params, move |reply| {
            let png = reply.and_then(|reply| {
                use base64::Engine as _;
                let encoded = reply.get("data").and_then(Value::as_str).ok_or("the page returned no image")?;
                base64::engine::general_purpose::STANDARD.decode(encoded).map_err(|error| error.to_string())
            });
            done(png);
        });
    }

    /// Sends the JSON of every `Page.screencastFrame` event to `frames`, until `stop_screencast`.
    pub(crate) fn start_screencast(&self, frames: UnboundedSender<String>) -> Result<(), String> {
        self.stop_screencast();
        let webview = self.state.borrow().webview.clone().ok_or("the browser is still starting")?;
        let handler = DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let mut json = PWSTR::null();
            unsafe { args.ParameterObjectAsJson(&mut json)? };
            let _ = frames.unbounded_send(take_pwstr(json));
            Ok(())
        }));
        let receiver = unsafe { webview.GetDevToolsProtocolEventReceiver(&HSTRING::from("Page.screencastFrame")) }.map_err(|error| error.to_string())?;
        let mut token = 0i64;
        unsafe { receiver.add_DevToolsProtocolEventReceived(&handler, &mut token) }.map_err(|error| error.to_string())?;
        self.state.borrow_mut().screencast = Some((receiver, token));
        Ok(())
    }

    pub(crate) fn stop_screencast(&self) {
        if let Some((receiver, token)) = self.state.borrow_mut().screencast.take() {
            let _ = unsafe { receiver.remove_DevToolsProtocolEventReceived(token) };
        }
    }

    pub(crate) fn devtools_call(&self, method: &str, params: Value, done: impl FnOnce(Result<Value, String>) + 'static) {
        let Some(webview) = self.state.borrow().webview.clone() else {
            return done(Err("the browser is still starting".to_string()));
        };
        let done_slot: Rc<RefCell<Option<Box<dyn FnOnce(Result<Value, String>)>>>> = Rc::new(RefCell::new(Some(Box::new(done))));
        let handler_slot = done_slot.clone();
        let handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |error, result| {
            let reply = match error {
                Ok(()) => serde_json::from_str(&result).map_err(|parse_error| parse_error.to_string()),
                Err(error) => Err(error.to_string()),
            };
            if let Some(done) = handler_slot.borrow_mut().take() {
                done(reply);
            }
            Ok(())
        }));
        let started = unsafe { webview.CallDevToolsProtocolMethod(&HSTRING::from(method), &HSTRING::from(params.to_string()), &handler) };
        if let Err(error) = started {
            eprintln!("browser: {method} failed to start: {error}");
            if let Some(done) = done_slot.borrow_mut().take() {
                done(Err(format!("{method} failed to start: {error}")));
            }
        }
    }
}

fn evaluation_value(reply: &Value) -> Result<Value, String> {
    if let Some(details) = reply.get("exceptionDetails") {
        let message = details.pointer("/exception/description").or_else(|| details.get("text")).and_then(Value::as_str).unwrap_or("script error");
        return Err(message.to_string());
    }
    Ok(reply.pointer("/result/value").cloned().unwrap_or(Value::Null))
}

#[cfg(test)]
mod dpi_tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn physical_rect_scales_logical_area() {
        let rect = physical_rect(Area { x: 10., y: 20., width: 100., height: 50. }, 1.5);
        assert_eq!((rect.left, rect.top, rect.right, rect.bottom), (15, 30, 165, 105));
    }

    #[::core::prelude::v1::test]
    fn scale_change_is_detected() {
        assert!(scale_changed(1., 1.5));
        assert!(!scale_changed(1.25, 1.25));
    }
}
