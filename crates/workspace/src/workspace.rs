//! Mirai's main window, laid out like Zed:
//! title bar on top, sidebar on the left, the open thread (or settings) in the middle,
//! the right dock (Explorer, Terminal, Git, Side chats, Search), and a status bar at the bottom.

mod accounts_actions;
mod accounts_add;
mod accounts_detail;
mod accounts_detail_sections;
mod accounts_list;
mod accounts_sign_in_methods;
mod accounts_view;
mod auto_save;
mod command_line_open;
mod hot_exit_restore;
mod ask_agent;
mod editor_ai;
mod inline_ai_edit;
mod history_view;
mod local_history;
mod project_index;
mod context_settings;
mod api_keys_list;
mod api_keys_mirai_agent;
mod api_keys_usage;
mod api_keys_view;
mod side_tabs;
mod agent_team;
mod brain_view;
mod debugger;
mod accounts_cards;
mod agy_ssh;
mod command_palette;
mod composer;
mod composer_access;
mod connectors_view;
mod settings_cards;
mod dialogs;
mod editor_status;
mod layout_state;
mod problems_panel;
mod testing;
mod task_runs;
mod encoding_picker;
mod recent_projects;
mod docs_window;
mod change_map;
mod diff_hunk_actions;
mod diff_items;
mod diff_rows;
mod diff_view;
mod drawer;
mod file_finder;
mod outline;
mod recent_files;
mod editor_split_upload;
mod live_server;
mod upload_check;
mod file_links;
mod fuzzy;
mod files_area;
mod bottom_panel;
mod browser;
use browser::{engine as browser_engine, overlay as browser_overlay, pane as browser_pane, urls as browser_urls};
mod dock_tabs;
mod right_dock;
mod layout_regions;
mod project_focus;
mod page_tabs;
mod editor_header;
mod editor_tabs;
mod explorer_resize;
mod git_view;
mod file_tabs;
mod git_diff_tab;
mod keymap;
mod lsp_view;
mod mcp_config;
mod composer_suggestion_keys;
mod mcp_servers_cards;
mod mcp_servers_view;
mod memory_sheet;
mod commit_drawer;
mod conflict_drawer;
mod git_ai;
mod pr_drawer;
mod context_strip;
mod worktree;
mod issue_worktree;
mod issue_picker;
mod mirai_mark;
mod mmwm_bridge;
mod notifications;
mod onboarding;
mod database;
mod project_mcp_sheet;
mod projects_view;
mod extension_glue;
mod ext_drag;
mod ext_icon_mask;
mod ext_dock_tabs;
mod ext_dock_tabs_saved;
mod ext_places;
mod ext_pins;
mod extension_debug;
mod extension_tasks;
mod extension_terminals;
mod extensions_view;
mod notes_view;
mod todo_agent;
mod todo_detail;
mod todo_list;
mod todo_view;
mod settings_list;
mod settings_view;
mod settings_modal;
mod settings_pages;
mod voice_devices;
mod voice_page;
mod ssh_import;
mod settings_editor_git;
mod sidebar;
mod splash;
mod status_bar;
mod update_status;
mod agent_cursor;
mod transfers;
mod thread_extras;
mod thread_tabs;
mod new_terminal_tab;
mod thread_view;
mod terminal_thread_rows;
mod terminal_thread_view;
mod new_menu;
mod thread_history;
mod server_browser;
mod server_files;
mod server_terminal;
mod deploy_drawer;
mod model_picker;
mod session_chips;
mod sign_in_needed;
mod chat_branch;
mod go_back;
mod paused_chains;
mod recent_threads;
mod settings_kit;
mod saved_prompts;
mod prompt_presets;
mod prompt_improver;
mod prompts_view;
mod rules_view;
mod review_drawer;
mod routing_settings;
mod thread_info;
mod thread_pr;
mod thread_uploads;
mod title_bar;
mod ui_state;
mod upload_approvals;
mod usage_view;
mod video_downloader;
mod wsl_folder;

use composer_input::{chat_pickers, composer_kit, composer_mic, composer_paste, file_picker, follow_ups, mention_expand, symbol_mentions, table_mentions, token_counter};
use chat_transcript::{chat_list, empty_chat_backdrop};
use claude_panel::ClaudePanel;
use editor_pane::EditorPane;
use git_panel::{GitGraph, GitPanel, GitPanelEvent};
use search_panel::{SearchPanel, SearchPanelEvent};
use project_panel::{ProjectPanel, ProjectPanelEvent};
use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::component::resizable::{h_resizable, resizable_panel};
use gpui_kit::component::{ActiveTheme as _, TitleBar, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use hub::{HubCall, HubHandle};
use ui_probe::ProbeExt as _;

pub use settings_view::SettingsTab;
pub use status_bar::set_app_version;

/// The side-by-side panels, left to right. Only visible ones are added to the layout,
/// so every drag handle belongs to a panel you can see.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum PanelKind {
    Sidebar,
    Middle,
    Dock,
}

/// Smallest width of each panel. Dragging stops there; the user closes panels by hand.
/// Narrowest a side panel may get when the window is too small for every panel's normal minimum.
const SQUEEZED_PANEL_WIDTH: f32 = 220.;
/// Room for the resize handles.
const WINDOW_CHROME_WIDTH: f32 = 4.;

/// Widths for the fixed side panels that fit the window: when they and the middle's minimum do not fit,
/// the file panel gives way first, then the threads sidebar, then the leader. Saved widths are untouched.
fn fit_side_panels(window_width: f32, side_panels: &mut [(PanelKind, f32)]) {
    let middle_minimum = panel_min_width(PanelKind::Middle);
    let mut overflow = side_panels.iter().map(|(_, width)| width).sum::<f32>() + middle_minimum + WINDOW_CHROME_WIDTH - window_width;
    for kind in [PanelKind::Dock, PanelKind::Sidebar] {
        if overflow <= 0. {
            break;
        }
        if let Some((_, width)) = side_panels.iter_mut().find(|(panel, _)| *panel == kind) {
            let shrink = overflow.min(*width - SQUEEZED_PANEL_WIDTH).max(0.);
            *width -= shrink;
            overflow -= shrink;
        }
    }
}

fn panel_min_width(kind: PanelKind) -> f32 {
    match kind {
        PanelKind::Sidebar => 260.,
        PanelKind::Dock => 360.,
        PanelKind::Middle => 500.,
    }
}

/// What the middle area shows.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Thread,
    Usage,
    Database,
    Todo,
    Extensions,
    /// Branches and the commit graph of the open project.
    Git,
    /// The project brain as a map: every file, what agents read and changed, and their notes.
    Brain,
    Settings(SettingsTab),
    /// A webview panel an extension opened; the number indexes `MiraiWindow::ext_panels`.
    ExtPanel(u32),
}

pub struct MiraiWindow {
    hub: HubHandle,
    /// The last notice shown as a toast, so each new notice pops once.
    last_toast: Option<String>,
    notice_center: notifications::NoticeCenter,
    todo: Entity<todo_view::TodoView>,
    extensions: Entity<extensions_view::ExtensionsView>,
    /// The app's shared host of VS Code extensions (one per process); extension tabs have their own.
    ext_host: Entity<ext_host_ui::ExtHost>,
    /// Webview panels (host and handle), by `Page::ExtPanel` number; a closed one is left empty.
    ext_panels: Vec<Option<(Entity<ext_host_ui::ExtHost>, String)>>,
    /// Terminals extensions opened, by the host's id: bottom panel tab and title.
    ext_terminals: std::collections::HashMap<String, (u32, String)>,
    /// Where each extension view container lives, by container id (absent = the left side bar).
    ext_places: std::collections::HashMap<String, ext_places::ExtPlace>,
    /// Containers with a button on the activity bar, by id; None = never chosen, all of them (see `ext_pins.rs`).
    pinned_ext: Option<Vec<String>>,
    /// The activity bar's More and Extensions menus.
    activity_menus: side_tabs::ActivityMenus,
    activity_popover: status_bar::ActivityPopover,
    /// The extension tab the right panel shows instead of the chat, by tab id.
    dock_ext: Option<u32>,
    /// The extension tabs of every project, in tab order (see `ext_dock_tabs.rs`).
    dock_ext_tabs: Vec<ext_dock_tabs::DockExtTab>,
    dock_ext_memory: ext_dock_tabs::DockExtMemory,
    /// An extension icon is being dragged: the drop zones show.
    ext_dragging: bool,
    seen_thread_states: std::collections::HashMap<String, (agent::thread::ThreadState, bool)>,
    /// The open thread; None = the empty "start a thread" page.
    selected_thread: Option<String>,
    /// Thread ids open as tabs, in order.
    thread_tabs: Vec<String>,
    page: Page,
    search: Entity<InputState>,
    composer: Entity<TextareaState>,
    /// Settings fields (global rules, project rules, Kaggle paste, new workspace name).
    settings_inputs: settings_view::SettingsInputs,
    /// Settings shown as a modal over the window, and what the app last applied from them.
    settings_modal: settings_modal::SettingsModal,
    update_status: Entity<update_status::UpdateStatus>,
    api_keys: api_keys_view::ApiKeysPage,
    /// Settings → MCP servers rows opened to show their tools.
    expanded_mcp_servers: std::collections::HashSet<String>,
    accounts_ui: accounts_view::AccountsUi,
    project_filters: projects_view::ProjectFilters,
    connector_form: connectors_view::ConnectorForm,
    transfers: transfers::Transfers,
    /// The right drawer laid over the window, when open.
    drawer: Option<drawer::Drawer>,
    /// Drawers hidden under the open one; closing the open one brings the last back.
    drawer_stack: Vec<drawer::Drawer>,
    outline: Option<Entity<outline::OutlineView>>,
    outline_open: bool,
    outline_in_drawer: bool,
    mysql: database::MysqlInputs,
    usage: usage_view::UsageState,
    claude_panel: Entity<ClaudePanel>,
    dock: right_dock::RightDock,
    browsers: std::collections::HashMap<u32, browser_pane::BrowserState>,
    browser_shared: browser_pane::BrowserShared,
    /// The bottom panel's terminals, one shell panel per Terminal tab.
    extra_terminals: std::collections::HashMap<u32, Entity<ClaudePanel>>,
    /// Terminal tab id → the normalized project folder it belongs to. The bottom panel shows the open project's.
    terminal_projects: std::collections::HashMap<u32, String>,
    show_sidebar: bool,
    /// The title bar shows the File / Edit / View menu row instead of the project and branch.
    project_panel: Entity<ProjectPanel>,
    git_panel: Entity<GitPanel>,
    git_graph: Entity<GitGraph>,
    brain_view: Entity<brain_view::BrainView>,
    search_panel: Entity<SearchPanel>,
    editor_pane: Entity<EditorPane>,
    git_diffs: git_diff_tab::GitDiffTabs,
    /// The left side bar's view (threads, files, search or source control); `show_sidebar` hides it.
    side_view: layout_regions::SideView,
    /// The bottom panel under the editor: the open project's terminals as tabs.
    bottom_open: bool,
    bottom_tab: layout_regions::BottomTab,
    /// The terminal tab the bottom panel shows.
    bottom_terminal: u32,
    /// The chat panel on the right (thread tabs: chats and terminal threads).
    chat_open: bool,
    /// One project at a time: what each project had open, and the known project folders.
    project_focus: project_focus::ProjectFocus,
    /// Pages open as tabs in the editor area's strip (Settings, Usage, Todo, Database, Extensions).
    open_pages: Vec<Page>,
    /// The bottom panel's height (named after the Problems panel it replaced, as it is saved).
    problems_height: f32,
    /// A panel edge moved and the sizes are not saved yet; they are saved when the mouse button goes up.
    layout_unsaved: bool,
    layout_save_task: Option<Task<()>>,
    bounds_save_task: Option<Task<()>>,
    pub(crate) dock_on_left: bool,
    pub(crate) sidebar_search_open: bool,
    problems_scroll: ScrollHandle,
    pub(crate) collapsed_problem_files: std::collections::HashSet<std::path::PathBuf>,
    /// The Problems view shows the whole project's check results instead of the open files.
    pub(crate) problems_project_scope: bool,
    /// tasks.json runs: their output and the problems they found.
    pub(crate) task_runs: task_runs::TaskRuns,
    /// The Testing side bar view: discovered tests, runs and output.
    pub(crate) testing: testing::TestingState,
    pub(crate) debugger: debugger::DebuggerState,
    /// Branch (or short hash) of the project's git HEAD; None outside a git folder.
    git_branch: Option<String>,
    /// Folder the project panel shows now.
    project_root: String,
    /// Saved panel widths in pixels (0 = default).
    sidebar_width: f32,
    /// The right dock's width.
    claude_panel_width: f32,
    /// The live split of the main panels (sidebar, dock, middle); kept so the fitted widths can be applied.
    main_layout_state: Entity<gpui_kit::component::resizable::ResizableState>,
    /// The fitted widths last pushed into `main_layout_state`.
    applied_panel_widths: std::cell::RefCell<Vec<(PanelKind, f32)>>,
    /// Frames spent pushing the current fitted widths; stops so a drag is not snapped back.
    panel_sync_tries: std::cell::Cell<u32>,
    /// The open thread shows its file diffs instead of the conversation.
    show_changes: bool,
    /// Leader thread whose team room replaces its conversation (Join chat); None = the thread view.
    team_room_open: Option<String>,
    team_room_scroll: ScrollHandle,
    /// The room's next post id when last drawn; a change scrolls to the newest post.
    team_room_newest: std::cell::Cell<u64>,
    /// The room's tabs, open rows, diff panel, notes picker, unread line, reply target, @You toast and New team page.
    team_ui: agent_team::RoomUi,
    /// File whose Revert was clicked once; a second click reverts it.
    pending_revert: Option<String>,
    /// A terminal's Ask or Fix waiting for the next frame to go into the chat box.
    pending_ask: Option<String>,
    /// Diff lines shown in a card of the Changes view after "Show more", by thread and path.
    change_lines_shown: std::collections::HashMap<String, usize>,
    /// The open thread's conversation as a virtual list.
    messages: chat_list::ChatList,
    /// Terminal threads (CLI sessions) as stored, and the state of their page.
    terminal_threads: terminal_thread_rows::TerminalThreadList,
    terminal_page: terminal_thread_view::TerminalThreadPage,
    changes_scroll: ScrollHandle,
    sidebar_scroll: ScrollHandle,
    /// The thread details panel on the right (context, files, checks).
    show_thread_info: bool,
    /// Threads picked with Ctrl/Shift+click in the sidebar, for archive or delete in one go.
    picked_threads: Vec<String>,
    pub(crate) expanded_thread_lists: Vec<String>,
    /// Thread groups folded in the sidebar (this window only).
    pub(crate) folded_groups: Vec<String>,
    /// Ctrl+Tab through recent threads: the list as it was at the first press, where we are, and when we moved last.
    pub(crate) recent_cycle: Option<crate::recent_threads::RecentCycle>,
    pub(crate) sort_projects_by_name: bool,
    pub(crate) show_all_projects: bool,
    pub(crate) detailed_threads: bool,
    pub(crate) select_mode: bool,
    /// The sidebar's thread order as last drawn, for Shift+click ranges.
    visible_thread_order: Vec<String>,
    /// Hub revision last seen by the window watcher; caches compare against it.
    hub_changes: u64,
    /// Hub revision the thread tabs were last pruned at.
    tabs_pruned_revision: Option<u64>,
    sidebar_cache: Option<(sidebar::SidebarKey, std::time::Instant, std::rc::Rc<sidebar::SidebarLayout>)>,
    pick_anchor: Option<String>,
    /// This window is in front, so the thread it shows counts as read.
    main_window_active: bool,
    /// The thread the message list last showed, to jump to its end when another one opens.
    last_shown_thread: Option<String>,
    focus_handle: FocusHandle,
    /// Item count of the open thread at the last draw, to follow new output.
    last_item_count: usize,
    /// The worker thread whose session has been warmed (opened proactively so models load
    // before the user clicks the model pill).
    warmed_worker_thread: Option<String>,
    /// Open page and thread as last saved to preferences, for session restore.
    remembered_view: (String, String),
    file_picker: file_picker::FilePicker,
    /// Shown above the message box while an `@mention` is being typed.
    file_suggestions: Vec<file_picker::Suggestion>,
    /// Row of the slash commands popup that Enter or Tab picks.
    command_highlight: usize,
    file_highlight: usize,
    file_suggestions_dismissed: bool,
    /// True while the composer had focus and nothing else took it; a closed popover then hands focus back.
    composer_had_focus: std::cell::Cell<bool>,
    composer_row_width: composer_kit::ControlRowWidth,
    team_composer_row_width: composer_kit::ControlRowWidth,
    /// A thread was just opened by "New thread": the next paint puts the cursor in the composer.
    composer_focus_wanted: std::cell::Cell<bool>,
    /// Smart routing picked in the "+" menu before any thread exists; sent with the first message.
    draft_routing: Option<bool>,
    /// The account, model and thinking picked before any thread exists; the first message starts on them.
    draft_choice: mmwm::data::draft_choice::DraftChoice,
    /// The last "Go back", while it can be undone.
    went_back: Option<go_back::WentBack>,
    /// Auto-start switch, read from the registry once (reg.exe is too slow for every draw).
    autostart_on: Option<bool>,
    /// Per language group: the server command found on PATH (looked up once, when Look opens).
    lsp_commands: Option<Vec<(&'static str, Option<String>)>>,
    /// Agent upload plans already shown as a dialog.
    shown_upload_approvals: std::collections::HashSet<u64>,
    thread_uploads: thread_uploads::ThreadUploads,
    splash: splash::Splash,
    onboarding: onboarding::Onboarding,
    _subscriptions: Vec<Subscription>,
    _hub_watch: Task<()>,
}

mod window_new;
mod window_actions;
mod window_layout;
mod window_pages;
use window_pages::*;
mod window_notices;
use window_notices::*;
mod window_render;
mod window_open;
mod window_close_guard;
pub use window_open::*;
