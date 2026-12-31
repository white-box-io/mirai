//! The window side of VS Code extensions: starts the app's one extension host, answers the host requests only a
//! window can answer (webviews, status bar, messages, editors, terminals), and draws what extensions contribute
//! (view containers with webview views, webview panels, status bar items, notifications).
//!
//! One shared `ExtHost` entity per process (`ExtHost::global`) runs every extension; each extension tab of the right
//! panel has one of its own (`ExtHost::for_tab`) that runs only its extension, in the project it was opened in.
//! The workspace embeds their elements and reacts to their events.

mod commands;
pub mod config;
pub mod contributions;
pub mod custom_editors;
pub mod debug;
mod editors;
mod file_watch;
mod messages;
mod notice_card;
pub mod palette;
mod process;
mod quick_input;
mod quick_input_view;
mod render;
mod status_bar;
pub mod tasks;
pub mod testing;
mod webviews;
pub mod when;
mod workspace_edit;

use std::collections::HashMap;
use std::path::PathBuf;

use futures::StreamExt as _;
use futures::channel::mpsc::{UnboundedSender, unbounded};
use gpui_kit::*;
use serde_json::Value;
use vscode_exthost::app_host::Linked;
use vscode_exthost::main_thread::UiRequest;
use vscode_exthost::rpc::Reply;
use vscode_exthost::scan::ScannedExtension;

pub use contributions::{ContributedCommand, ContributedKeybinding, Contributions, ViewContainer};
pub use ext_webview::WebviewEvent;
pub use messages::notice_stack;
pub use status_bar::HostTrouble;

use process::HostProcess;
pub use process::stop_hosts_running;

/// What the workspace does for extensions.
#[derive(Debug, Clone)]
pub enum ExtHostEvent {
    OpenFile { path: PathBuf, line: Option<u32>, preserve_focus: bool },
    /// `vscode.diff`: both sides as files (content provider text is written to temp files first).
    OpenDiff { left: PathBuf, right: PathBuf, title: String },
    /// Show the view container in the side bar (`$show` of a webview view, `workbench.view.extension.<id>`).
    RevealContainer(String),
    /// A webview panel opened or wants to show: open its tab.
    OpenPanel(String),
    ClosePanel(String),
    /// `createTerminal`; `id` is the host's id for it, used by the three events after it.
    CreateTerminal { id: String, name: String, cwd: Option<PathBuf>, shell: Option<String>, args: Vec<String>, env: Vec<(String, String)> },
    TerminalSendText { id: String, text: String, execute: bool },
    TerminalShow(String),
    TerminalDispose(String),
    /// `workspace.applyEdit`: file operations are done; apply the text edits of `edit` (a WorkspaceEditDto)
    /// and answer with `ExtHost::answer_workspace_edit`.
    ApplyTextEdits { req: Option<u32>, edit: Value },
    /// `tasks.fetchTasks`: answer `req` with `ExtHost::answer` and the `ITaskDTO`s (only of type `kind` when set).
    FetchTasks { req: Option<u32>, kind: Option<String> },
    /// `tasks.executeTask`: run `task` (an `ITaskDTO` or a `{ id, workspaceFolder }` handle), answer `req` with
    /// `tasks::execution_dto`.
    RunTask { req: Option<u32>, task: Value },
    /// `TaskExecution.terminate`: stop the task with this id, then answer `req`.
    StopTask { req: Option<u32>, id: String },
    /// `vscode.debug.startDebugging`: start `config` (a launch.json name or a whole configuration), answer `req` with
    /// whether it started.
    StartDebugging { req: Option<u32>, config: Value },
    /// `vscode.debug.stopDebugging`: stop the debug session, then answer `req`.
    StopDebugging { req: Option<u32> },
    /// Anything drawn changed (containers, status bar, notices): redraw.
    Changed,
}

impl EventEmitter<ExtHostEvent> for ExtHost {}

#[derive(Debug, Clone, PartialEq)]
pub enum HostStatus {
    /// Not started yet, or off for the reason given.
    Off(String),
    Starting,
    Running,
}

pub struct ExtHost {
    process: HostProcess,
    /// The one extension an extension tab runs; `None` runs them all.
    only: Option<String>,
    pub(crate) linked: Option<Linked>,
    pub status: HostStatus,
    pub(crate) extensions: Vec<ScannedExtension>,
    pub contributions: Contributions,
    pub(crate) webviews: webviews::Webviews,
    pub(crate) status_bar: status_bar::StatusBar,
    pub(crate) notices: messages::Notices,
    /// Output channels by id: label and text.
    pub(crate) outputs: HashMap<String, (String, String)>,
    /// Extensions' file watchers (`createFileSystemWatcher`).
    pub(crate) file_watches: file_watch::FileWatches,
    /// The open quick pick or input box.
    pub(crate) quick: Option<quick_input::QuickInput>,
    /// Containers whose `when` holds and that have a view to show; worked out when context keys change, not per frame.
    visible_containers: Vec<usize>,
    pub(crate) page_events: UnboundedSender<WebviewEvent>,
    /// Per window, Mirai's popups, menus and tooltips last frame: webviews cut these out so they show above.
    pub(crate) covers: render::Covers,
    /// Windows where something Mirai draws above everything (settings, a drawer, a quick pick, a drag) hides every
    /// webview. Read when a webview paints, so a pane that still draws doesn't show its webview again.
    pub(crate) hidden_in: render::HiddenIn,
    folders: Vec<PathBuf>,
    /// The `ExtensionState` version last drawn, to redraw when extensions set context keys.
    seen_state: u64,
    /// The host trouble last drawn: a crash changes the state without touching the version.
    seen_trouble: Option<HostTrouble>,
    watching: bool,
}

struct GlobalExtHost(Entity<ExtHost>);

impl Global for GlobalExtHost {}

impl ExtHost {
    /// The process's one `ExtHost`, made on first use.
    pub fn global(cx: &mut App) -> Entity<ExtHost> {
        if let Some(existing) = cx.try_global::<GlobalExtHost>() {
            return existing.0.clone();
        }
        let entity = cx.new(|cx| ExtHost::new(HostProcess::Shared, None, cx));
        cx.set_global(GlobalExtHost(entity.clone()));
        entity
    }

    /// A host of its own for one extension tab. Dropping the entity stops it. It shares `shared`'s covers, so its
    /// webviews step aside for popups and hide under the settings like all others.
    pub fn for_tab(shared: &Entity<ExtHost>, extension_id: String, cx: &mut App) -> Entity<ExtHost> {
        let (covers, hidden_in) = {
            let shared = shared.read(cx);
            (shared.covers.clone(), shared.hidden_in.clone())
        };
        cx.new(|cx| {
            let mut host = ExtHost::new(HostProcess::own(&extension_id), Some(extension_id), cx);
            host.covers = covers;
            host.hidden_in = hidden_in;
            host
        })
    }

    fn new(process: HostProcess, only: Option<String>, cx: &mut Context<Self>) -> Self {
        let (page_events, mut receiver) = unbounded::<WebviewEvent>();
        cx.spawn(async move |this, cx| {
            while let Some(event) = receiver.next().await {
                if this.update(cx, |this, cx| this.handle_page_event(event, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        ExtHost {
            process,
            only,
            linked: None,
            status: HostStatus::Off("not started".into()),
            extensions: Vec::new(),
            contributions: Contributions::default(),
            webviews: webviews::Webviews::default(),
            status_bar: status_bar::StatusBar::default(),
            notices: messages::Notices::default(),
            outputs: HashMap::new(),
            file_watches: Default::default(),
            quick: None,
            visible_containers: Vec::new(),
            page_events,
            covers: render::Covers::default(),
            hidden_in: render::HiddenIn::default(),
            folders: Vec::new(),
            seen_state: 0,
            seen_trouble: None,
            watching: false,
        }
    }

    /// Starts the host for `folders` (the open project) unless it already runs. Cheap to call often.
    /// A host that runs for another project keeps running: it gets the new folders, so extensions, their webviews and
    /// status bar items stay as they were across a project switch.
    pub fn ensure_started(&mut self, folders: Vec<PathBuf>, cx: &mut Context<Self>) {
        if matches!(self.status, HostStatus::Running | HostStatus::Starting) {
            if self.folders != folders {
                self.folders = folders.clone();
                // While starting, `finish_start` sends the folders once the host is linked.
                if let (HostStatus::Running, Some(linked)) = (&self.status, &self.linked) {
                    linked.handle.set_folders(folders);
                }
            }
            return;
        }
        let off_for_good = matches!(&self.status, HostStatus::Off(reason) if reason != "not started") && self.folders == folders;
        if off_for_good {
            return;
        }
        self.restart(folders, cx);
    }

    /// Starts again for the same project, after an extension was installed or removed.
    pub fn restart_current(&mut self, cx: &mut Context<Self>) {
        if !self.folders.is_empty() || matches!(self.status, HostStatus::Running) {
            self.restart(self.folders.clone(), cx);
        } else {
            self.status = HostStatus::Off("not started".into());
        }
    }

    /// Starts (again) with what is installed now: the first start, or after an install or uninstall.
    pub fn restart(&mut self, folders: Vec<PathBuf>, cx: &mut Context<Self>) {
        self.folders = folders.clone();
        self.status = HostStatus::Starting;
        self.webviews.clear_all();
        self.status_bar.clear();
        self.quick = None;
        let only = self.only.clone();
        cx.spawn(async move |this, cx| {
            let prepared = cx.background_executor().spawn(async move { config::prepare(folders, only.as_deref()) }).await;
            this.update(cx, |this, cx| this.finish_start(prepared, cx)).ok();
        })
        .detach();
        cx.notify();
    }

    fn finish_start(&mut self, prepared: Result<vscode_exthost::supervisor::Config, String>, cx: &mut Context<Self>) {
        let mut config = match prepared {
            Ok(config) => config,
            Err(reason) => {
                self.process.host().stop();
                self.linked = None;
                self.status = HostStatus::Off(reason);
                cx.emit(ExtHostEvent::Changed);
                return;
            }
        };
        let started_folders = config.folders.clone();
        self.extensions = config.extensions.clone();
        self.contributions = contributions::read(&self.extensions);
        self.refresh_visible_containers();
        let (sender, mut receiver) = unbounded::<UiRequest>();
        config.ui_sink = Some(std::sync::Arc::new(move |request| drop(sender.unbounded_send(request))));
        cx.spawn(async move |this, cx| {
            while let Some(request) = receiver.next().await {
                if this.update(cx, |this, cx| this.handle_request(request, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        // Stopping a host that already runs waits for it to exit, so the start happens off the UI thread.
        let process = self.process.clone();
        cx.spawn(async move |this, cx| {
            let linked = cx.background_executor().spawn(async move { process.start(config) }).await;
            this.update(cx, |this, cx| {
                // The project changed while the host was starting.
                if this.folders != started_folders {
                    linked.handle.set_folders(this.folders.clone());
                }
                this.linked = Some(linked);
                this.status = HostStatus::Running;
                this.watch_state(cx);
                cx.emit(ExtHostEvent::Changed);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Redraws when extensions change context keys or commands (they decide which views show).
    fn watch_state(&mut self, cx: &mut Context<Self>) {
        if self.watching {
            return;
        }
        self.watching = true;
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(std::time::Duration::from_millis(500)).await;
                let keep_going = this
                    .update(cx, |this, cx| {
                        let Some(linked) = &this.linked else {
                            this.watching = false;
                            return false;
                        };
                        let version = linked.shared.lock().unwrap().version;
                        let trouble = this.host_trouble();
                        if version != this.seen_state || trouble != this.seen_trouble {
                            this.seen_state = version;
                            this.seen_trouble = trouble;
                            this.refresh_visible_containers();
                            cx.emit(ExtHostEvent::Changed);
                            cx.notify();
                        }
                        true
                    })
                    .unwrap_or(false);
                if !keep_going {
                    break;
                }
            }
        })
        .detach();
    }

    /// The running host. Requests can come in before `finish_start` stored it, so the process is asked too.
    pub(crate) fn link(&self) -> Option<Linked> {
        self.linked.clone().or_else(|| self.process.host().linked())
    }

    /// Answers host request `req` (once).
    pub(crate) fn reply(&self, req: Option<u32>, value: Value) {
        let (Some(req), Some(linked)) = (req, self.link()) else { return };
        let reply = if value.is_null() { Reply::Empty } else { Reply::Json(value) };
        linked.handle.reply(req, Ok(reply));
    }

    pub(crate) fn reply_error(&self, req: Option<u32>, message: &str) {
        let (Some(req), Some(linked)) = (req, self.link()) else { return };
        linked.handle.reply(req, Err(vscode_exthost::main_thread::error("Error", message)));
    }

    /// Sends `proxy.method` to the host; buffers as `{"$vsbuffer": base64}`.
    pub(crate) fn send(&self, proxy: &str, method: &str, args: Vec<Value>) {
        if let Some(linked) = self.link() {
            linked.handle.notify_with_buffers(proxy, method, args);
        }
    }

    fn refresh_visible_containers(&mut self) {
        let context = self.context_keys();
        self.visible_containers = self
            .contributions
            .containers
            .iter()
            .enumerate()
            .filter(|(_, container)| when::holds(&container.when, &context) && container.views.iter().any(|view| when::holds(&view.when, &context)))
            .map(|(index, _)| index)
            .collect();
    }

    /// The view containers to show in the activity bar, by index into `contributions.containers`.
    pub fn visible_containers(&self) -> &[usize] {
        &self.visible_containers
    }

    /// Context keys extensions set, for `when` clauses.
    pub fn context_keys(&self) -> HashMap<String, Value> {
        self.linked.as_ref().map(|linked| linked.shared.lock().unwrap().when_context()).unwrap_or_default()
    }

    fn handle_request(&mut self, request: UiRequest, cx: &mut Context<Self>) {
        match request.proxy {
            "MainThreadWebviews" | "MainThreadWebviewPanels" | "MainThreadWebviewViews" => self.handle_webview_request(request, cx),
            "MainThreadStatusBar" => self.handle_status_bar_request(request, cx),
            "MainThreadQuickOpen" => self.handle_quick_open_request(request, cx),
            "MainThreadMessageService" | "MainThreadProgress" | "MainThreadDialogs" | "MainThreadClipboard" | "MainThreadOutputService" => self.handle_message_request(request, cx),
            "MainThreadCommands" => self.handle_command_request(request, cx),
            "MainThreadBulkEdits" => self.handle_workspace_edit(request, cx),
            "MainThreadFileSystemEventService" => self.handle_file_watch_request(request, cx),
            "MainThreadTask" => self.handle_task_request(request, cx),
            "MainThreadDebugService" => self.handle_debug_request(request, cx),
            "MainThreadTextEditors" | "MainThreadDocuments" | "MainThreadWindow" | "MainThreadTerminalService" => self.handle_editor_request(request, cx),
            _ => self.reply(request.req, Value::Null),
        }
    }
}
