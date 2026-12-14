//! The Browser panes' state and behaviour: page events, picking an element, errors, reload on save,
//! local server detection and the commands agents send through mirai-mcp. Drawing is in `browser_view.rs`.
//! Every Browser dock tab is one `BrowserState` with its own WebView2, keyed by the tab's id.

use std::collections::{HashSet, VecDeque};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures::StreamExt as _;
use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use futures::channel::oneshot;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;
use serde_json::{Value, json};

use crate::MiraiWindow;
use crate::browser::agent_queue::QueuedCommand;
use crate::browser_engine::{Area, BrowserEngine, BrowserEvent, PopupRequest};
use crate::browser_overlay::OverlayPhase;
use crate::browser_urls::{local_urls_in, normalize_address, short_host};
use crate::dock_tabs::DockPane;

const MAX_ERRORS: usize = 100;
const RELOAD_DEBOUNCE: Duration = Duration::from_millis(300);
const SERVER_SCAN_EVERY: Duration = Duration::from_secs(2);
const LOAD_TIMEOUT: Duration = Duration::from_secs(30);
const IGNORED_FOLDERS: [&str; 5] = [".git", "target", "node_modules", ".mirai", ".hive"];

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Device {
    Responsive,
    Phone,
    Tablet,
    Desktop,
}

impl Device {
    pub(crate) const ALL: [Device; 4] = [Device::Responsive, Device::Phone, Device::Tablet, Device::Desktop];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Device::Responsive => "Fit",
            Device::Phone => "390",
            Device::Tablet => "820",
            Device::Desktop => "1280",
        }
    }

    pub(crate) fn tooltip(self) -> &'static str {
        match self {
            Device::Responsive => "Responsive: fill the pane",
            Device::Phone => "Phone, 390 px wide",
            Device::Tablet => "Tablet, 820 px wide",
            Device::Desktop => "Desktop, 1280 px wide",
        }
    }

    /// Page width in CSS pixels; None fills the pane.
    pub(crate) fn width(self) -> Option<f32> {
        match self {
            Device::Responsive => None,
            Device::Phone => Some(390.),
            Device::Tablet => Some(820.),
            Device::Desktop => Some(1280.),
        }
    }
}

pub(crate) struct PageError {
    pub source: String,
    pub text: String,
}

/// What every browser tab shares: the "server is running" notice, the reload setting and the agent loops.
pub(crate) struct BrowserShared {
    pub server_url: Option<String>,
    dismissed_servers: HashSet<String>,
    pub reload_on_save: bool,
    /// The browser tab that was in front last, for agent commands while another pane shows.
    pub last_active: Option<u32>,
    /// The browser tab each agent thread used last (thread id to tab id).
    pub agent_tabs: std::collections::HashMap<String, u32>,
    /// Where popups, menus, tooltips and dialogs are right now (see `browser_overlay.rs`).
    pub overlays: Vec<Area>,
    /// Old page pictures waiting for `Window::drop_image` to free their GPU copy.
    pub pending_image_drops: Vec<Arc<RenderImage>>,
    pub library: crate::browser::library::Library,
    pub sites: crate::browser::site_memory::SiteMemory,
    pub downloads: Vec<Download>,
    /// Addresses of closed tabs, newest last, for Ctrl+Shift+T.
    pub closed_urls: Vec<String>,
    /// Address bar suggestions for the tab being typed in, and the highlighted row.
    pub suggestions: Vec<crate::browser::library::Suggestion>,
    pub suggestion_index: usize,
    _tasks: Vec<Task<()>>,
}

#[derive(Clone)]
pub(crate) struct Download {
    pub key: u64,
    pub url: String,
    pub path: String,
    pub received: i64,
    pub total: i64,
    /// None while running; Some(true) done, Some(false) failed or cancelled.
    pub finished: Option<bool>,
    pub paused: bool,
    /// The connection broke but the download can continue (Retry).
    pub interrupted: bool,
}

impl BrowserShared {
    pub(crate) fn new() -> Self {
        Self {
            server_url: None,
            dismissed_servers: HashSet::new(),
            reload_on_save: agent::store::load_preferences().browser_reload_on_save,
            last_active: None,
            agent_tabs: Default::default(),
            overlays: Vec::new(),
            pending_image_drops: Vec::new(),
            library: crate::browser::library::Library::load(),
            sites: Default::default(),
            downloads: Vec::new(),
            closed_urls: Vec::new(),
            suggestions: Vec::new(),
            suggestion_index: 0,
            _tasks: Vec::new(),
        }
    }
}

pub(crate) struct BrowserState {
    /// An agent opened this tab: it uses the separate agent profile (own logins and cookies).
    pub agent_profile: bool,
    pub engine: Option<Rc<BrowserEngine>>,
    pub start_error: Option<String>,
    pub events: UnboundedSender<BrowserEvent>,
    events_receiver: Option<UnboundedReceiver<BrowserEvent>>,
    /// Made the first time the tab is drawn (it needs the window).
    pub address: Option<Entity<InputState>>,
    pub url: String,
    pub title: String,
    pub pending_url: Option<String>,
    pub popup: Option<PopupRequest>,
    pub device: Device,
    pub picking: bool,
    pub errors: Vec<PageError>,
    pub errors_open: bool,
    pub overlay: OverlayPhase,
    /// The last picture of the page, shown while an overlay hides the live page.
    pub snapshot: Option<Arc<RenderImage>>,
    /// A picture taken when the mouse went down on the browser frame, ready before a menu opens.
    pub warm_snapshot: Option<(std::time::Instant, Arc<RenderImage>)>,
    pub overlay_timer: Option<Task<()>>,
    pub(crate) load_waiters: Vec<oneshot::Sender<Result<Value, String>>>,
    /// A page load is running: the toolbar shows Stop instead of Reload.
    pub loading: bool,
    /// Why the last load failed (url, reason). The pane shows it instead of the page.
    pub load_error: Option<(String, String)>,
    /// Set after one automatic reload for a crash; a second crash shows the error instead.
    pub crash_reloaded: bool,
    load_timer: Option<Task<()>>,
    pub favicon: Option<Arc<Image>>,
    pub playing_audio: bool,
    pub muted: bool,
    /// When the tab went out of view; the memory saver pauses or unloads it after a while.
    pub hidden_since: Option<std::time::Instant>,
    pub suspended: bool,
    /// Agents keep their tab awake for a while after each command.
    pub last_agent_use: Option<std::time::Instant>,
    /// Find in page: the input, shown while Some.
    pub find: Option<Entity<InputState>>,
    /// Find in page: (matches, the one shown), when the engine reports counts.
    pub find_count: Option<(i32, i32)>,
    /// The page answered the last load with this HTTP error (400 and up).
    pub http_status: Option<u16>,
    /// Questions for the person (dialogs, logins, access requests), the first one shown in a bar.
    pub prompts: VecDeque<page_prompts::PromptBar>,
    /// Agent commands running on this tab (waits included), so page dialogs are answered for the agent.
    pub(crate) agent_active: u32,
    /// One agent command runs at a time; the rest wait in `agent_queue`, in order.
    pub(crate) agent_busy: bool,
    pub(crate) agent_queue: VecDeque<QueuedCommand>,
    /// Dialogs the agent never saw because they were answered for it; added to the command's answer.
    pub(crate) agent_dialogs: Arc<Mutex<Vec<Value>>>,
    reload_task: Option<Task<()>>,
    watcher: Option<(PathBuf, notify::RecommendedWatcher)>,
    _tasks: Vec<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl BrowserState {
    pub(crate) fn blank(pending_url: Option<String>) -> Self {
        let (events, receiver) = unbounded();
        Self {
            agent_profile: false,
            engine: None,
            start_error: None,
            events,
            events_receiver: Some(receiver),
            address: None,
            url: String::new(),
            title: String::new(),
            pending_url,
            popup: None,
            device: Device::Responsive,
            picking: false,
            errors: Vec::new(),
            errors_open: false,
            overlay: OverlayPhase::Clear,
            snapshot: None,
            warm_snapshot: None,
            overlay_timer: None,
            load_waiters: Vec::new(),
            loading: false,
            load_error: None,
            crash_reloaded: false,
            load_timer: None,
            favicon: None,
            playing_audio: false,
            muted: false,
            hidden_since: None,
            suspended: false,
            last_agent_use: None,
            find: None,
            find_count: None,
            http_status: None,
            prompts: VecDeque::new(),
            agent_active: 0,
            agent_busy: false,
            agent_queue: VecDeque::new(),
            agent_dialogs: Arc::default(),
            reload_task: None,
            watcher: None,
            _tasks: Vec::new(),
            _subscriptions: Vec::new(),
        }
    }

    fn shown_url(&self) -> &str {
        if self.url.is_empty() { self.pending_url.as_deref().unwrap_or_default() } else { &self.url }
    }

    /// The tab label once there is a page: its title, or its host while untitled.
    pub(crate) fn page_label(&self) -> Option<String> {
        if !self.title.trim().is_empty() {
            return Some(self.title.trim().to_string());
        }
        let url = self.shown_url();
        (!url.is_empty() && url != "about:blank").then(|| short_host(url).to_string())
    }

    /// The address saved with the dock tabs.
    pub(crate) fn saved_url(&self) -> String {
        let url = self.shown_url();
        if url == "about:blank" { String::new() } else { url.to_string() }
    }
}

pub(crate) fn temp_image_path(prefix: &str) -> PathBuf {
    let folder = crate::browser::screenshots::screenshot_folder();
    let _ = std::fs::create_dir_all(&folder);
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|elapsed| elapsed.as_millis()).unwrap_or_default();
    folder.join(format!("{prefix}-{stamp}.png"))
}

fn area_from(rect: &Value) -> Area {
    let number = |key: &str| rect.get(key).and_then(Value::as_f64).unwrap_or_default() as f32;
    Area { x: number("x"), y: number("y"), width: number("width"), height: number("height") }
}

mod lifecycle;
mod visibility;
mod reload_pick;
mod load_state;
mod page_features;
mod tab_actions;
mod memory_saver;
mod live_tab_limit;
mod site_zoom;
pub(crate) use live_tab_limit::max_live_tabs;
mod page_prompts;
mod page_tools;
pub(crate) use page_prompts::http_status_text;
mod library_pages;
mod bookmark_transfer;
mod agent_profile;
mod session;
mod saved_passwords;
mod site_permission_actions;
mod download_status;
pub(crate) use download_status::{DownloadStatus, download_status, download_status_label};
mod translate;
mod translate_text;
pub(crate) use translate::language_menu_label;
