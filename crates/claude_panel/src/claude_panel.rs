//! The right panel: Claude Code as the leader. The real `claude --dangerously-skip-permissions` CLI runs in
//! terminal tabs, one project per tab, so Claude has your own MCP servers, model switching, slash commands and
//! every built-in tool, plus a mirai-mcp link scoped to that tab's project to run the workers.

mod adapter;
mod launcher;
pub use launcher::LAUNCHER_BACKDROP;
mod launcher_run;
mod terminal_recent;
mod shell_picker;
pub use shell_picker::shell_choices;
pub mod transcript;
mod run_as_user;
mod saved_sessions;
mod terminal_tabs;
pub mod terminal_threads;
mod terminal_thread_api;

mod cline_sessions;

pub use adapter::LeaderCli;
pub use terminal_tabs::{bind_keys, default_bindings};

use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use hub::HubHandle;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LeaderTab {
    Chat,
    Terminal,
}

/// Sent when the launcher started a terminal that is stored as a thread, when a bottom panel's last shell closed,
/// or when Ask or Fix was pressed in one of the panel's terminals.
pub enum ClaudePanelEvent {
    TerminalThreadStarted(terminal_threads::TerminalThread),
    ShellPanelEmpty,
    AskAgent(terminal::AskAgent),
}

impl EventEmitter<ClaudePanelEvent> for ClaudePanel {}

/// Redraws the panel when a terminal changes, and passes its Ask and Fix on to the window.
pub(crate) fn watch_terminal(view: &Entity<terminal::TerminalView>, cx: &mut Context<ClaudePanel>) -> Subscription {
    cx.subscribe(view, |_, _, event: &terminal::TerminalEvent, cx| {
        if let terminal::TerminalEvent::AskAgent(ask) = event {
            cx.emit(ClaudePanelEvent::AskAgent(ask.clone()));
        }
        cx.notify();
    })
}

pub struct ClaudePanel {
    /// The terminal thread (raw id) the workspace shows as a page; the dock does not draw it then.
    pub page_thread: Rc<RefCell<Option<String>>>,
    hub: HubHandle,
    tab: LeaderTab,
    /// The chat view; the workspace owns it because it draws threads.
    chat_view: Option<AnyView>,
    /// Claude CLI sessions; the first starts the first time the panel is drawn.
    terminal_tabs: Vec<terminal_tabs::TerminalTab>,
    active_terminal_tab: usize,
    terminal_counter: usize,
    terminal_error: Option<String>,
    leader_cli: adapter::LeaderCli,
    /// Account for new non-Claude sessions; None = the CLI's main login.
    leader_account: Option<adapter::LeaderAccount>,
    /// The terminal launcher: shown instead of a terminal while this is set.
    launcher: Option<launcher::LauncherChoice>,
    launcher_focus: FocusHandle,
    /// The launcher is drawn by the thread page (agent CLIs only), not by the dock.
    launcher_on_page: bool,
    /// The folder of the project open in the window; the launcher preselects it.
    active_folder: String,
    /// Only the main panel saves its tabs and restores them at start.
    persists: bool,
    /// A bottom panel terminal: plain shells in one project folder, never the launcher.
    shell_only: bool,
    /// The stored terminal threads, read once and kept current in memory.
    terminal_store: terminal_threads::ThreadStore,
}

impl ClaudePanel {
    pub fn new(hub: HubHandle, _window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut panel = Self { page_thread: Rc::default(), hub, tab: LeaderTab::Chat, chat_view: None, terminal_tabs: Vec::new(), active_terminal_tab: 0, terminal_counter: 0, terminal_error: None, leader_cli: adapter::LeaderCli::Claude, leader_account: None, launcher: None, launcher_focus: cx.focus_handle(), launcher_on_page: false, active_folder: String::new(), persists: true, shell_only: false, terminal_store: terminal_threads::ThreadStore::load() };
        shell_picker::apply_saved_scrollback();
        panel.restore_saved_tabs();
        panel
    }

    /// A bottom panel terminal for one project: opens the default shell in `active_folder` (no launcher),
    /// keeps that folder when the window switches project, and saves nothing.
    pub fn new_extra(hub: HubHandle, active_folder: String, cx: &mut Context<Self>) -> Self {
        Self { page_thread: Rc::default(), hub, tab: LeaderTab::Terminal, chat_view: None, terminal_tabs: Vec::new(), active_terminal_tab: 0, terminal_counter: 0, terminal_error: None, leader_cli: adapter::LeaderCli::Claude, leader_account: None, launcher: None, launcher_focus: cx.focus_handle(), launcher_on_page: false, active_folder, persists: false, shell_only: true, terminal_store: terminal_threads::ThreadStore::load() }
    }

    /// The project folder new tabs open in. A bottom shell panel keeps the project it was made for.
    pub fn set_active_folder(&mut self, folder: String) {
        if !self.shell_only {
            self.active_folder = folder;
        }
    }

    /// From the chat's start page: a terminal tab for `folder`, shown right away.
    pub fn open_terminal_in(&mut self, folder: String, name: String, window: &mut Window, cx: &mut Context<Self>) {
        self.tab = LeaderTab::Terminal;
        self.save_layout();
        self.new_terminal_tab_in(Some((folder, name)), window, cx);
        cx.notify();
    }

    /// A terminal tab running one command (ssh to a server), shown right away.
    pub fn open_command_terminal(&mut self, title: String, program: String, args: Vec<String>, folder: String, window: &mut Window, cx: &mut Context<Self>) {
        self.tab = LeaderTab::Terminal;
        self.open_command_tab(title, program, args, folder, window, cx);
    }

    /// Recent output of every started terminal tab.
    pub fn terminal_texts(&self, cx: &App) -> Vec<String> {
        self.terminal_tabs.iter().filter_map(|tab| tab.view.as_ref()).map(|view| view.read(cx).recent_text()).collect()
    }

    pub fn set_chat_view(&mut self, view: AnyView, cx: &mut Context<Self>) {
        self.chat_view = Some(view);
        cx.notify();
    }

    /// Which view shows: the side chat or the terminal tabs. The dock's panes pick it.
    pub fn show_tab(&mut self, tab: LeaderTab, cx: &mut Context<Self>) {
        if self.tab != tab {
            self.tab = tab;
            self.save_layout();
            cx.notify();
        }
    }

    fn render_terminal_body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        self.sync_dock_tabs();
        if self.shell_only && !self.has_dock_tabs() && self.terminal_error.is_none() {
            self.open_default_shell(window, cx);
        }
        let page_launcher = self.launcher_on_page && self.launcher.is_some();
        if !self.shell_only && !page_launcher && !self.has_dock_tabs() && self.launcher.is_none() {
            self.show_launcher(window, cx);
        }
        if page_launcher && !self.has_dock_tabs() {
            return v_flex().size_full().bg(theme.background).into_any_element();
        }
        if self.launcher.is_some() && !page_launcher {
            return self.render_launcher(cx);
        }
        if let Some(error) = &self.terminal_error {
            let shell_only = self.shell_only;
            let hint = if shell_only { "No shell could start. Check that PowerShell or another shell is installed." } else { "Is Claude Code installed? `claude` should be in ~/.local/bin or on PATH." };
            return v_flex()
                .size_full()
                .p_4()
                .gap_2()
                .child(div().text_size(ui::kit::tokens::text_ui(cx)).text_color(theme.danger).child(error.clone()))
                .child(ui::muted_row(hint, cx))
                .child(Button::new("claude-terminal-retry").outline().label("Try again").on_click(cx.listener(move |this, _, window, cx| {
                    if shell_only {
                        this.terminal_error = None;
                        this.open_default_shell(window, cx);
                    } else {
                        this.new_terminal_tab(window, cx);
                    }
                })))
                .into_any_element();
        }
        self.ensure_active_started(cx);
        let Some(view) = self.terminal_tabs.get(self.active_terminal_tab).and_then(|tab| tab.view.clone()) else { return div().into_any_element() };
        let exited = view.read(cx).has_exited();
        let exited_text = format!("{} exited.", self.terminal_tabs[self.active_terminal_tab].cli.label());
        v_flex()
            .size_full()
            .child(div().flex_1().min_h_0().child(self.render_tab_panes(view)))
            .when(exited, |column| {
                column.child(
                    h_flex()
                        .px_3()
                        .py_2()
                        .gap_2()
                        .items_center()
                        .border_t_1()
                        .border_color(theme.border)
                        .child(div().flex_1().text_size(ui::kit::tokens::text_ui(cx)).text_color(theme.muted_foreground).child(exited_text))
                        .child(Button::new("claude-terminal-restart").primary().icon(IconName::RotateCw).label("Start again").on_click(cx.listener(|this, _, window, cx| this.restart_active_terminal_tab(window, cx)))),
                )
            })
            .into_any_element()
    }
}

impl Render for ClaudePanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let showing_chat = self.tab == LeaderTab::Chat && self.chat_view.is_some();
        // The terminal keeps running while the chat shows; only its drawing is skipped.
        let (body, tab_strip) = match (showing_chat, self.chat_view.clone()) {
            (true, Some(chat)) => (chat.into_any_element(), None),
            _ => (self.render_terminal_body(window, cx), self.render_terminal_tab_strip(cx)),
        };
        v_flex()
            .size_full()
            .key_context(terminal_tabs::KEY_CONTEXT)
            .on_action(cx.listener(Self::on_new_terminal_tab))
            .on_action(cx.listener(Self::on_close_terminal_tab))
            .on_action(cx.listener(Self::on_next_terminal_tab))
            .on_action(cx.listener(Self::on_previous_terminal_tab))
            .on_action(cx.listener(Self::on_split_terminal_right))
            .on_action(cx.listener(Self::on_split_terminal_down))
            .min_w_0()
            .overflow_hidden()
            .bg(theme.background)
            .children(tab_strip)
            .child(div().flex_1().min_h_0().w_full().min_w_0().child(body))
    }
}
