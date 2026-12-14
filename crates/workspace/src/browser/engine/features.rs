//! Everyday browser features on top of the WebView2 page: site icons, downloads, sound, shortcuts,
//! zoom, DevTools, and pausing hidden tabs to save memory and CPU.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use futures::channel::mpsc::UnboundedSender;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{
    AcceleratorKeyPressedEventHandler, BytesReceivedChangedEventHandler, DownloadStartingEventHandler, FaviconChangedEventHandler, GetFaviconCompletedHandler,
    IsDocumentPlayingAudioChangedEventHandler, StateChangedEventHandler, TrySuspendCompletedHandler, take_pwstr,
};
use windows::Win32::System::Com::IStream;
use windows::core::{BOOL, Interface as _, PWSTR};

use super::{BrowserEngine, BrowserEvent, EngineState};

const VK_TAB: u32 = 0x09;
const VK_CONTROL: i32 = 0x11;
const VK_ALT: i32 = 0x12;
const VK_LEFT: u32 = 0x25;
const VK_RIGHT: u32 = 0x27;
const VK_SHIFT: i32 = 0x10;
const VK_F5: u32 = 0x74;
const VK_F12: u32 = 0x7B;
const VK_PLUS: u32 = 0xBB;
const VK_MINUS: u32 = 0xBD;
const VK_NUMPAD_PLUS: u32 = 0x6B;
const VK_NUMPAD_MINUS: u32 = 0x6D;

static NEXT_DOWNLOAD: AtomicU64 = AtomicU64::new(1);
static NEXT_OWNER: AtomicU64 = AtomicU64::new(1);

/// A running download and the engine (tab) it belongs to.
struct RunningDownload {
    owner: u64,
    operation: ICoreWebView2DownloadOperation,
}

thread_local! {
    /// Running downloads, so the downloads list can cancel them.
    static DOWNLOADS: RefCell<HashMap<u64, RunningDownload>> = RefCell::new(HashMap::new());
}

pub(crate) enum DownloadEvent {
    Started { key: u64, url: String, path: String, total: i64 },
    Progress { key: u64, received: i64 },
    Finished { key: u64, succeeded: bool },
    /// WebView2 stopped the download but can continue it: `paused` when the person paused it, else the connection broke.
    Interrupted { key: u64, paused: bool },
    /// The download runs (again).
    Running { key: u64, paused: bool },
}

fn key_is_down(virtual_key: i32) -> bool {
    (unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyState(virtual_key) } as u16 & 0x8000) != 0
}

/// "ctrl+t", "ctrl+shift+tab", "f12"... for the keys the browser handles itself; None for the rest.
fn shortcut_name(virtual_key: u32, control: bool, shift: bool, alt: bool) -> Option<String> {
    if alt {
        return match (control, shift, virtual_key) {
            (false, false, VK_LEFT) => Some("alt+left".to_string()),
            (false, false, VK_RIGHT) => Some("alt+right".to_string()),
            _ => None,
        };
    }
    let name = match (control, shift, virtual_key) {
        (false, false, VK_F5) => "f5".to_string(),
        (false, false, VK_F12) => "f12".to_string(),
        (true, true, VK_TAB) => "ctrl+shift+tab".to_string(),
        (true, false, VK_TAB) => "ctrl+tab".to_string(),
        (true, _, VK_PLUS | VK_NUMPAD_PLUS) => "ctrl+plus".to_string(),
        (true, false, VK_MINUS | VK_NUMPAD_MINUS) => "ctrl+minus".to_string(),
        (true, shift, letter @ (0x30 | 0x46 | 0x4C | 0x52 | 0x54 | 0x57 | 0x44 | 0x48 | 0x4A | 0x50)) => {
            let character = char::from_u32(letter)?.to_ascii_lowercase();
            if shift && character != 't' {
                return None;
            }
            if shift { format!("ctrl+shift+{character}") } else { format!("ctrl+{character}") }
        }
        _ => return None,
    };
    Some(name)
}

fn add_shortcut_handler(controller: &ICoreWebView2Controller, events: &UnboundedSender<BrowserEvent>) {
    let events = events.clone();
    let handler = AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else { return Ok(()) };
        let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
        unsafe { args.KeyEventKind(&mut kind)? };
        if kind != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN && kind != COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN {
            return Ok(());
        }
        let mut virtual_key = 0u32;
        unsafe { args.VirtualKey(&mut virtual_key)? };
        if let Some(name) = shortcut_name(virtual_key, key_is_down(VK_CONTROL), key_is_down(VK_SHIFT), key_is_down(VK_ALT)) {
            unsafe { args.SetHandled(true)? };
            let _ = events.unbounded_send(BrowserEvent::Shortcut(name));
        }
        Ok(())
    }));
    let mut token = 0i64;
    let _ = unsafe { controller.add_AcceleratorKeyPressed(&handler, &mut token) };
}

fn read_stream(stream: &IStream) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        let mut read = 0u32;
        let result = unsafe { stream.Read(chunk.as_mut_ptr().cast(), chunk.len() as u32, Some(&mut read)) };
        if result.is_err() || read == 0 {
            return bytes;
        }
        bytes.extend_from_slice(&chunk[..read as usize]);
    }
}

fn add_favicon_handler(webview: &ICoreWebView2, events: &UnboundedSender<BrowserEvent>) {
    let Ok(webview15) = webview.cast::<ICoreWebView2_15>() else { return };
    let events = events.clone();
    let handler = FaviconChangedEventHandler::create(Box::new(move |sender, _| {
        let Some(sender) = sender.and_then(|sender| sender.cast::<ICoreWebView2_15>().ok()) else { return Ok(()) };
        let events = events.clone();
        let done = GetFaviconCompletedHandler::create(Box::new(move |result, stream| {
            let bytes = if result.is_ok() { stream.as_ref().map(read_stream).unwrap_or_default() } else { Vec::new() };
            let _ = events.unbounded_send(BrowserEvent::Favicon(bytes));
            Ok(())
        }));
        unsafe { sender.GetFavicon(COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG, &done)? };
        Ok(())
    }));
    let mut token = 0i64;
    let _ = unsafe { webview15.add_FaviconChanged(&handler, &mut token) };
}

fn add_audio_handler(webview: &ICoreWebView2, events: &UnboundedSender<BrowserEvent>) {
    let Ok(webview8) = webview.cast::<ICoreWebView2_8>() else { return };
    let events = events.clone();
    let handler = IsDocumentPlayingAudioChangedEventHandler::create(Box::new(move |sender, _| {
        let Some(sender) = sender.and_then(|sender| sender.cast::<ICoreWebView2_8>().ok()) else { return Ok(()) };
        let mut playing = BOOL::default();
        unsafe { sender.IsDocumentPlayingAudio(&mut playing)? };
        let _ = events.unbounded_send(BrowserEvent::Audio(playing.as_bool()));
        Ok(())
    }));
    let mut token = 0i64;
    let _ = unsafe { webview8.add_IsDocumentPlayingAudioChanged(&handler, &mut token) };
}

fn watch_download(key: u64, operation: &ICoreWebView2DownloadOperation, events: &UnboundedSender<BrowserEvent>) {
    let progress_events = events.clone();
    let on_progress = BytesReceivedChangedEventHandler::create(Box::new(move |operation, _| {
        let Some(operation) = operation else { return Ok(()) };
        let mut received = 0i64;
        unsafe { operation.BytesReceived(&mut received)? };
        let _ = progress_events.unbounded_send(BrowserEvent::Download(DownloadEvent::Progress { key, received }));
        Ok(())
    }));
    let state_events = events.clone();
    let on_state = StateChangedEventHandler::create(Box::new(move |operation, _| {
        let Some(operation) = operation else { return Ok(()) };
        let mut state = COREWEBVIEW2_DOWNLOAD_STATE::default();
        unsafe { operation.State(&mut state)? };
        if state == COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS {
            let _ = state_events.unbounded_send(BrowserEvent::Download(DownloadEvent::Running { key, paused: false }));
            return Ok(());
        }
        let mut can_resume = BOOL::default();
        let _ = unsafe { operation.CanResume(&mut can_resume) };
        let still_tracked = DOWNLOADS.with(|downloads| downloads.borrow().contains_key(&key));
        if state == COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED && can_resume.as_bool() && still_tracked {
            let mut reason = COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON::default();
            let _ = unsafe { operation.InterruptReason(&mut reason) };
            let paused = reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED;
            let _ = state_events.unbounded_send(BrowserEvent::Download(DownloadEvent::Interrupted { key, paused }));
            return Ok(());
        }
        DOWNLOADS.with(|downloads| downloads.borrow_mut().remove(&key));
        let succeeded = state == COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED;
        let _ = state_events.unbounded_send(BrowserEvent::Download(DownloadEvent::Finished { key, succeeded }));
        Ok(())
    }));
    let mut token = 0i64;
    unsafe {
        let _ = operation.add_BytesReceivedChanged(&on_progress, &mut token);
        let _ = operation.add_StateChanged(&on_state, &mut token);
    }
}

/// Hides WebView2's own download popup; the downloads list in the toolbar shows them instead.
fn add_download_handler(webview: &ICoreWebView2, events: &UnboundedSender<BrowserEvent>, owner: u64) {
    let Ok(webview4) = webview.cast::<ICoreWebView2_4>() else { return };
    let events = events.clone();
    let handler = DownloadStartingEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else { return Ok(()) };
        let operation = unsafe { args.DownloadOperation()? };
        unsafe { args.SetHandled(true)? };
        let (mut uri, mut path, mut total) = (PWSTR::null(), PWSTR::null(), 0i64);
        unsafe {
            operation.Uri(&mut uri)?;
            args.ResultFilePath(&mut path)?;
            operation.TotalBytesToReceive(&mut total)?;
        }
        let key = NEXT_DOWNLOAD.fetch_add(1, Ordering::Relaxed);
        watch_download(key, &operation, &events);
        DOWNLOADS.with(|downloads| downloads.borrow_mut().insert(key, RunningDownload { owner, operation }));
        let _ = events.unbounded_send(BrowserEvent::Download(DownloadEvent::Started { key, url: take_pwstr(uri), path: take_pwstr(path), total }));
        Ok(())
    }));
    let mut token = 0i64;
    let _ = unsafe { webview4.add_DownloadStarting(&handler, &mut token) };
}

pub(super) fn add_feature_handlers(controller: &ICoreWebView2Controller, webview: &ICoreWebView2, events: &UnboundedSender<BrowserEvent>, owner: u64) {
    add_shortcut_handler(controller, events);
    add_favicon_handler(webview, events);
    add_audio_handler(webview, events);
    add_download_handler(webview, events, owner);
    enable_autofill(webview);
    super::ad_block::add_ad_blocker(webview);
}

/// Saves passwords and fills forms like Edge does. WebView2 keeps them in the browser profile.
fn enable_autofill(webview: &ICoreWebView2) {
    let Ok(settings) = (unsafe { webview.Settings() }).and_then(|settings| settings.cast::<ICoreWebView2Settings4>()) else { return };
    unsafe {
        let _ = settings.SetIsPasswordAutosaveEnabled(true);
        let _ = settings.SetIsGeneralAutofillEnabled(true);
    }
}

pub(crate) fn cancel_download(key: u64) {
    if let Some(entry) = DOWNLOADS.with(|downloads| downloads.borrow_mut().remove(&key)) {
        let _ = unsafe { entry.operation.Cancel() };
    }
}

/// Pauses a running download. False when it is not running any more.
pub(crate) fn pause_download(key: u64) -> bool {
    let operation = DOWNLOADS.with(|downloads| downloads.borrow().get(&key).map(|entry| entry.operation.clone()));
    operation.is_some_and(|operation| unsafe { operation.Pause() }.is_ok())
}

/// Continues a paused or interrupted download. False when WebView2 cannot continue it.
pub(crate) fn resume_download(key: u64) -> bool {
    let operation = DOWNLOADS.with(|downloads| downloads.borrow().get(&key).map(|entry| entry.operation.clone()));
    operation.is_some_and(|operation| unsafe { operation.Resume() }.is_ok())
}

thread_local! {
    /// Engines dropped while a WebView2 callback held their state; closed on the next free moment.
    static DEFERRED_CLOSES: RefCell<Vec<Rc<RefCell<EngineState>>>> = const { RefCell::new(Vec::new()) };
}

pub(super) fn next_owner_id() -> u64 {
    NEXT_OWNER.fetch_add(1, Ordering::Relaxed)
}

/// Cancels and forgets the running downloads of one closed tab.
fn cancel_downloads_of(owner: u64) {
    let keys: Vec<u64> = DOWNLOADS.with(|downloads| downloads.borrow().iter().filter(|(_, entry)| entry.owner == owner).map(|(key, _)| *key).collect());
    for key in keys {
        let entry = DOWNLOADS.with(|downloads| downloads.borrow_mut().remove(&key));
        if let Some(entry) = entry {
            let _ = unsafe { entry.operation.Cancel() };
        }
    }
}

/// False when a callback holds the state right now.
fn try_close_state(state: &Rc<RefCell<EngineState>>) -> bool {
    let Ok(mut state) = state.try_borrow_mut() else { return false };
    state.screencast = None;
    if let Some(controller) = state.controller.take() {
        let _ = unsafe { controller.Close() };
    }
    state.webview = None;
    true
}

pub(super) fn close_deferred_engines() {
    let waiting = DEFERRED_CLOSES.with(|waiting| match waiting.try_borrow_mut() {
        Ok(mut waiting) => std::mem::take(&mut *waiting),
        Err(_) => Vec::new(),
    });
    for state in waiting {
        if !try_close_state(&state) {
            DEFERRED_CLOSES.with(|waiting| waiting.borrow_mut().push(state));
        }
    }
}

/// Closing the controller ends the page process; without it a closed tab keeps its memory.
impl Drop for BrowserEngine {
    fn drop(&mut self) {
        cancel_downloads_of(self.owner);
        if !try_close_state(&self.state) {
            let state = self.state.clone();
            DEFERRED_CLOSES.with(|waiting| waiting.borrow_mut().push(state));
        }
    }
}

impl BrowserEngine {
    /// Pauses a hidden page: no scripts or timers, and Windows may trim its memory. Resumed when shown.
    pub(crate) fn suspend(&self) {
        let state = self.state.borrow();
        let Some(webview3) = state.webview.as_ref().and_then(|webview| webview.cast::<ICoreWebView2_3>().ok()) else { return };
        let done = TrySuspendCompletedHandler::create(Box::new(|_, _| Ok(())));
        let _ = unsafe { webview3.TrySuspend(&done) };
    }

    pub(crate) fn resume(&self) {
        let state = self.state.borrow();
        if let Some(webview3) = state.webview.as_ref().and_then(|webview| webview.cast::<ICoreWebView2_3>().ok()) {
            let _ = unsafe { webview3.Resume() };
        }
    }

    pub(crate) fn zoom(&self) -> f64 {
        let mut factor = 1.0;
        if let Some(controller) = &self.state.borrow().controller {
            let _ = unsafe { controller.ZoomFactor(&mut factor) };
        }
        factor
    }

    pub(crate) fn set_zoom(&self, factor: f64) {
        if let Some(controller) = &self.state.borrow().controller {
            let _ = unsafe { controller.SetZoomFactor(factor.clamp(0.25, 5.0)) };
        }
    }

    pub(crate) fn open_devtools(&self) {
        if let Some(webview) = &self.state.borrow().webview {
            let _ = unsafe { webview.OpenDevToolsWindow() };
        }
    }

    /// Opens the print dialog, which also offers "Save as PDF".
    pub(crate) fn print(&self) {
        if !self.show_print_ui() {
            self.run_script("window.print()");
        }
    }

    /// Shows or hides the clean reading view over the page.
    pub(crate) fn toggle_reader(&self) {
        self.run_script(include_str!("../scripts/reader.js"));
    }

    pub(crate) fn set_muted(&self, muted: bool) {
        let state = self.state.borrow();
        if let Some(webview8) = state.webview.as_ref().and_then(|webview| webview.cast::<ICoreWebView2_8>().ok()) {
            let _ = unsafe { webview8.SetIsMuted(muted) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcut_names() {
        assert_eq!(shortcut_name(0x54, true, false, false).as_deref(), Some("ctrl+t"));
        assert_eq!(shortcut_name(0x54, true, true, false).as_deref(), Some("ctrl+shift+t"));
        assert_eq!(shortcut_name(0x57, true, true, false), None);
        assert_eq!(shortcut_name(VK_TAB, true, true, false).as_deref(), Some("ctrl+shift+tab"));
        assert_eq!(shortcut_name(VK_F12, false, false, false).as_deref(), Some("f12"));
        assert_eq!(shortcut_name(0x41, true, false, false), None);
        assert_eq!(shortcut_name(0x48, true, false, false).as_deref(), Some("ctrl+h"));
        assert_eq!(shortcut_name(0x4A, true, false, false).as_deref(), Some("ctrl+j"));
        assert_eq!(shortcut_name(0x50, true, false, false).as_deref(), Some("ctrl+p"));
        assert_eq!(shortcut_name(VK_LEFT, false, false, true).as_deref(), Some("alt+left"));
        assert_eq!(shortcut_name(VK_RIGHT, false, false, true).as_deref(), Some("alt+right"));
        assert_eq!(shortcut_name(VK_LEFT, false, false, false), None);
    }
}
