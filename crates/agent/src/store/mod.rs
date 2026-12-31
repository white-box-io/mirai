//! Thread history and preferences on disk: small JSON files, written atomically.

mod look;
mod prefs_store;
mod prefs_writer;
mod threads_file;

pub(crate) use prefs_store::preferences_path;
pub use prefs_store::{flush_preferences, load_preferences, preferences_revision, save_preferences};
pub use threads_file::{load, save, save_shared};

/// The agent account and model last used to send a todo to an agent. Empty agent = auto.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct TodoAgentChoice {
    #[serde(default)]
    pub agent_id: String,
    #[serde(default)]
    pub model: String,
}

/// Small user choices that survive a restart.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Preferences {
    /// Accent colour (hex like #E8722F) per account id, shown on the account's avatar in Settings > Accounts.
    #[serde(default)]
    pub account_accents: std::collections::BTreeMap<String, String>,
    /// Dev MCP (UI control server on 127.0.0.1:10131 for UI tests). Off by default.
    #[serde(default)]
    pub dev_mcp: bool,
    /// Short UI sounds are on unless this is set (a new default-on switch). The old `ui_sounds` key is
    /// ignored on purpose, so everyone starts with sounds on once; the next save drops it.
    #[serde(default)]
    pub ui_sounds_off: bool,
    /// Error lens: a line's problem text also drawn after the line. Off by default (the text shows on hover).
    #[serde(default)]
    pub editor_error_lens: bool,
    /// UI sound volume 0-100; None = 60.
    #[serde(default)]
    pub ui_volume: Option<u8>,
    /// Agent teams: "ask" (the leader asks you before adding a member, the default) or "free".
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub team_growth: String,
    /// Agent teams: most members a new team may hold; None = 8.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team_max_size: Option<u8>,
    /// Let the terminal's glass show through instead of painting the theme background.
    /// Off by default (the old `solid_background` key is ignored on purpose: solid is the new default).
    #[serde(default)]
    pub glass: bool,
    /// Palette name (see ui::theme::PALETTES); empty = default.
    #[serde(default)]
    pub theme: String,
    #[serde(default)]
    pub hide_details: bool,
    /// Project folders used before, newest first. The first is where new threads open.
    #[serde(default)]
    pub recent_folders: Vec<String>,
    /// Project folders added here without a saved project entry.
    #[serde(default)]
    pub own_projects: Vec<String>,
    /// Projects folded shut in the sidebar.
    #[serde(default)]
    pub folded_projects: Vec<String>,
    /// Thread ids pinned to the top of the sidebar.
    #[serde(default)]
    pub pinned_threads: Vec<String>,
    /// Projects whose thread list shows every thread, not just the first few.
    #[serde(default)]
    pub expanded_thread_lists: Vec<String>,
    /// Sidebar projects sorted by name instead of recent activity.
    #[serde(default)]
    pub sort_projects_by_name: bool,
    /// Sidebar shows every project's threads, not just the working project's.
    #[serde(default)]
    pub sidebar_show_all_projects: bool,
    /// Sidebar thread rows with three lines (title, agent, last reply).
    #[serde(default)]
    pub sidebar_detailed_threads: bool,
    /// Projects hidden from the sidebar (folder and threads kept).
    #[serde(default)]
    pub archived_projects: Vec<String>,
    /// Display names: folder -> name.
    #[serde(default)]
    pub project_names: std::collections::BTreeMap<String, String>,
    /// Workspace names (e.g. Office, Personal), in order.
    #[serde(default)]
    pub workspaces: Vec<String>,
    /// Project folder -> workspace name. A project without one shows only under "all".
    #[serde(default)]
    pub project_workspaces: std::collections::BTreeMap<String, String>,
    /// Workspace shown in the sidebar; empty = all.
    #[serde(default)]
    pub workspace: String,
    /// The access level picked last; new threads you start get it.
    #[serde(default)]
    pub default_access: crate::access::AccessLevel,
    /// Agent id new threads start on.
    #[serde(default)]
    pub default_agent: String,
    /// Keep agents ready is on unless this is set (a new default-on switch).
    #[serde(default)]
    pub keep_agents_ready_off: bool,
    /// Older switch, no longer read: the outline used to be on by default.
    #[serde(default)]
    pub repo_map_off: bool,
    /// "Attach project outline to new threads": off unless set, since agents call brain_overview when they need it.
    #[serde(default)]
    pub repo_map_on: bool,
    /// Re-attached files go out in full (no diffs) when set.
    #[serde(default)]
    pub delta_off: bool,
    /// Long tool output is never trimmed when set.
    #[serde(default)]
    pub tool_output_trim_off: bool,
    /// Command output is never shortened (filters from the `compress` crate) when set.
    #[serde(default)]
    pub shorten_output_off: bool,
    /// Token budget of the project outline; 0 = default.
    #[serde(default)]
    pub repo_map_budget: u32,
    /// Longest command, log or SQL result Mirai's own tools return, in tokens; 0 = default.
    #[serde(default)]
    pub tool_output_max_tokens: u32,
    /// Context use (percent) at which a thread offers to compact; 0 = default.
    #[serde(default)]
    pub compact_threshold_percent: u32,
    /// Read-only questions asked again with the same files get the saved answer.
    #[serde(default)]
    pub answer_cache: bool,
    /// Off switch for the project checks that run after a turn (on by default).
    #[serde(default)]
    pub project_checks_off: bool,
    /// Most fix rounds a failing check may send back to a thread; 0 = default.
    #[serde(default)]
    pub check_fix_rounds: u32,
    /// Off switch for adding project lessons to a new thread's first message (on by default).
    #[serde(default)]
    pub project_lessons_off: bool,
    /// Off switch for the project brain (on by default): its tools, Mirai's brain-first rules, the brain
    /// map on a thread's first message, and the live feed of agents' reads and edits.
    #[serde(default)]
    pub brain_off: bool,
    /// The Brain tab's side panel (file card, busiest files, live list) is hidden when set.
    #[serde(default)]
    pub brain_side_hidden: bool,
    /// Smart routing (off by default): a thread's first message goes to the cheapest free account when small,
    /// or is planned by the strong account and built by the cheap one when large.
    #[serde(default)]
    pub smart_routing: bool,
    /// Account id that writes the plan of a large task (and reviews the result when `routing_review_final`).
    #[serde(default)]
    pub routing_strong_account: String,
    /// After a planned build, the strong account reviews the final diff once.
    #[serde(default)]
    pub routing_review_final: bool,
    /// Provider kinds from cheapest to dearest; empty = the built-in order.
    #[serde(default)]
    pub routing_cost_order: Vec<String>,
    /// Old "Keep ready 1/2" choices. Only read: `migrate_keep_ready` moves them into `keep_warm_accounts` on load.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keep_ready_accounts: Vec<String>,
    /// Accounts with "Keep warm": always running, never frozen, one spare session ready.
    #[serde(default)]
    pub keep_warm_accounts: Vec<String>,
    /// Width of the left sidebar and the Claude panel, in pixels (0 = default).
    #[serde(default)]
    pub sidebar_width: f32,
    #[serde(default)]
    pub sidebar_hidden: bool,
    #[serde(default)]
    pub claude_panel_width: f32,
    /// Todo page: width of the detail panel in pixels (0 = default).
    #[serde(default)]
    pub todo_detail_width: f32,
    /// Todo page "Send to agent": last agent id and model per project folder (key is the normalised folder).
    #[serde(default)]
    pub todo_agent_choice: std::collections::BTreeMap<String, TodoAgentChoice>,
    /// The right dock (claude_panel_width is its width): closed, its tab names and the active one.
    #[serde(default)]
    pub claude_panel_hidden: bool,
    #[serde(default)]
    pub dock_tabs: Vec<String>,
    #[serde(default)]
    pub dock_active: usize,
    /// Browser pane: reload the page when a project file is saved.
    #[serde(default)]
    pub browser_reload_on_save: bool,
    /// Browser pane: let ads and trackers load (the ad blocker is on by default).
    #[serde(default)]
    pub browser_allow_ads: bool,
    /// Browser pane: agent tabs share the user's logins (default off: agents get their own profile).
    #[serde(default)]
    pub browser_agents_use_my_logins: bool,
    /// Browser pane: the "Save passwords" switch was turned off (default on, so this stays false).
    #[serde(default)]
    pub browser_save_passwords_off: bool,
    /// Browser pane: most tabs kept alive at once; the least recently used hidden tab sleeps beyond it (0 = default, 8).
    #[serde(default)]
    pub browser_max_live_tabs: usize,
    /// Browser pane "Translate page": target language (empty = English).
    #[serde(default)]
    pub browser_translate_language: String,
    /// Browser tabs (saved like dock_tabs) from when the whole Browser was closed, brought back when it opens again.
    #[serde(default)]
    pub browser_closed_session: Vec<String>,
    /// File tree panel: "right" (default, empty too) or "left"; width in pixels (0 = default).
    #[serde(default)]
    pub project_panel_side: String,
    #[serde(default)]
    pub project_panel_hidden: bool,
    #[serde(default)]
    pub project_panel_width: f32,
    /// Height of the Problems panel under the editor, in pixels (0 = default).
    #[serde(default)]
    pub problems_panel_height: f32,
    /// Main window: [x, y, width, height] in logical pixels when not maximized; empty = default.
    #[serde(default)]
    pub window_frame: Vec<f32>,
    #[serde(default)]
    pub window_not_maximized: bool,
    /// Language groups without a language server: rust, php, typescript, python, css, html, json.
    #[serde(default)]
    pub lsp_disabled: Vec<String>,
    /// Theme names for dark and light mode (empty = Mirai v2 Dark / Light).
    #[serde(default)]
    pub dark_theme_name: String,
    #[serde(default)]
    pub light_theme_name: String,
    /// File icon theme name (empty = Seti, built in).
    #[serde(default)]
    pub icon_theme_name: String,
    /// Editor: long lines do not wrap (default wraps).
    #[serde(default)]
    pub editor_no_wrap: bool,
    /// Editor: spaces per indent (0 = the default, 4).
    #[serde(default)]
    pub editor_tab_size: usize,
    #[serde(default)]
    pub editor_show_whitespace: bool,
    /// Editor: no inline git blame after the cursor line (default on).
    #[serde(default)]
    pub editor_inline_blame_off: bool,
    /// Editor: no sticky scroll header lines (default on).
    #[serde(default)]
    pub editor_sticky_scroll_off: bool,
    /// Editor: no preview tabs (default: a single click opens a tab the next click replaces).
    #[serde(default)]
    pub editor_preview_tabs_off: bool,
    /// Editor auto-save: "" or "off", "delay" (1 s after the last edit) or "focus" (when focus leaves the file or window).
    #[serde(default)]
    pub editor_auto_save: String,
    /// Editor: ask to save unsaved files on close instead of keeping them for the next start (hot exit, default on).
    #[serde(default)]
    pub hot_exit_off: bool,
    /// Editor: no Prettier on save (default formats when Prettier is found).
    #[serde(default)]
    pub format_on_save_off: bool,
    /// Editor: upload a server-linked file after each save (default off).
    #[serde(default)]
    pub upload_on_save: bool,
    /// Agent uploads (office_upload) go without the approval step (default off: the user approves each one).
    /// Every file check still applies, server copies are still backed up, and each upload is logged.
    #[serde(default)]
    pub upload_without_asking: bool,
    /// Editor: pull and back up a server-linked file when it is opened (default on; this flag switches it off).
    #[serde(default)]
    pub pull_on_open_off: bool,
    /// Per-language format on save (key: language group like "php"); a missing key follows the global switch.
    #[serde(default)]
    pub format_on_save_languages: std::collections::HashMap<String, bool>,
    /// Editor: no local history copy on save (default on).
    #[serde(default)]
    pub local_history_off: bool,
    /// Editor: hide the minimap on the right edge.
    #[serde(default)]
    pub editor_minimap_off: bool,
    #[serde(default)]
    pub notifications_off: bool,
    /// Say "X finished" aloud when a worker turn ends.
    #[serde(default)]
    pub speak_results: bool,
    /// Session restore: the thread and page that were open.
    #[serde(default)]
    pub open_thread: String,
    /// Thread tabs that were open.
    #[serde(default)]
    pub open_threads: Vec<String>,
    #[serde(default)]
    pub open_page: String,
    /// mirai-mcp's port (0 = 10130). Read by `paths::mcp_port` at start.
    #[serde(default)]
    pub mcp_port: u16,
    /// mysql.exe for loading pulled tables (empty = XAMPP's default). Read by `paths::local_mysql`.
    #[serde(default)]
    pub local_mysql: String,
    /// Show the Kaggle and Zed settings tabs (off for most people).
    #[serde(default)]
    pub show_extra_tabs: bool,
    /// Put the right dock (explorer, editor) left of the thread area.
    #[serde(default)]
    pub dock_on_left: bool,
    /// Explorer file tree width in px; 0 means the default.
    #[serde(default)]
    pub explorer_tree_width: f32,
    /// Git History tab: height in px of the changed-files card; 0 means the default.
    #[serde(default)]
    pub git_commit_card_height: f32,
    /// Hide the dotted scene behind the empty thread page (off = shown).
    #[serde(default)]
    pub hide_empty_chat_backdrop: bool,
    /// Hide the blurred scene behind a running thread (off = shown).
    #[serde(default)]
    pub hide_thread_backdrop: bool,
    /// Blur of the scene behind a thread, 0 to 100. None means the default.
    #[serde(default)]
    pub backdrop_blur_percent: Option<u8>,
    /// The first-launch welcome tour was finished or skipped.
    #[serde(default)]
    pub onboarding_done: bool,
    /// The animation shown while a thread works.
    #[serde(default)]
    pub working_animation: WorkingAnimation,
    /// App updates: "auto", "notify" or "off". Empty means auto.
    #[serde(default)]
    pub update_mode: String,
    /// Editor font size in px; 0 = the built-in size.
    #[serde(default)]
    pub editor_font_size: f32,
    /// Editor font family; empty = the built-in code font.
    #[serde(default)]
    pub editor_font_family: String,
    /// Editor line height as a multiple of the font size; 0 = the editor's own.
    #[serde(default)]
    pub editor_line_height: f32,
    /// Glob patterns hidden from the file tree and the file finder.
    #[serde(default)]
    pub files_exclude: Vec<String>,
    /// Glob patterns skipped by project search.
    #[serde(default)]
    pub search_exclude: Vec<String>,
    /// Save removes spaces at the end of lines.
    #[serde(default)]
    pub trim_trailing_whitespace: bool,
    /// Save adds one newline at the end of the file.
    #[serde(default)]
    pub insert_final_newline: bool,
    /// Terminal font size in px; 0 = the built-in size.
    #[serde(default)]
    pub terminal_font_size: f32,
    /// Terminal font family; empty = the built-in code font.
    #[serde(default)]
    pub terminal_font_family: String,
    /// Key of the shell new terminals start (pwsh, powershell, cmd, gitbash, wsl); empty = first installed.
    #[serde(default)]
    pub terminal_shell: String,
    /// Tab key inserts a tab character (default inserts spaces).
    #[serde(default)]
    pub editor_use_tabs: bool,
    /// "line" (default, empty too), "block" or "underline".
    #[serde(default)]
    pub editor_cursor_style: String,
    /// Cursor does not blink (default blinks).
    #[serde(default)]
    pub editor_cursor_blink_off: bool,
    /// No indent guides (default on).
    #[serde(default)]
    pub editor_indent_guides_off: bool,
    /// No bracket pair guide (default on).
    #[serde(default)]
    pub editor_bracket_guides_off: bool,
    /// "auto" (default, empty too), "lf" or "crlf" for new files.
    #[serde(default)]
    pub default_line_ending: String,
    /// "utf8" (default, empty too), "utf16le", "windows1252" and so on, for new files.
    #[serde(default)]
    pub default_encoding: String,
    #[serde(default)]
    pub format_on_paste: bool,
    /// Off: every file uses the tab size setting, even when its own lines are indented another way.
    #[serde(default)]
    pub editor_detect_indentation_off: bool,
    /// Columns where the editor draws a thin vertical line, like "80" or "120".
    #[serde(default)]
    pub editor_rulers: Vec<String>,
    /// Ctrl + mouse wheel changes the editor font size.
    #[serde(default)]
    pub mouse_wheel_zoom: bool,
    #[serde(default)]
    pub git_autofetch: bool,
    /// Seconds between automatic fetches; 0 = 180.
    #[serde(default)]
    pub git_autofetch_seconds: u32,
    /// "round" (default, empty too), "soft" or "sharp".
    #[serde(default)]
    pub ui_corners: String,
    /// Corner radius in px that overrides `ui_corners`; None = follow the corner choice.
    #[serde(default)]
    pub ui_radius: Option<f32>,
    /// The design the look was last set for (`store::look`). Older than the app's: the new design is put on once.
    #[serde(default)]
    pub look_version: u32,
    /// Extension view containers shown as activity bar buttons, by container id. None = never chosen: every
    /// container counts as pinned, as before the Extensions menu existed.
    #[serde(default)]
    pub pinned_extensions: Option<Vec<String>>,
}

/// The loader drawn under a running thread.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WorkingAnimation {
    /// The 3x3 chevron sweep.
    Drive,
    /// The Mirai mark, its petals lighting up one by one.
    #[default]
    Bloom,
}

const WORKING_ANIMATION_UNSET: u8 = u8::MAX;
static WORKING_ANIMATION_CACHE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(WORKING_ANIMATION_UNSET);

fn working_animation_code(animation: WorkingAnimation) -> u8 {
    match animation {
        WorkingAnimation::Drive => 0,
        WorkingAnimation::Bloom => 1,
    }
}

/// The chosen working animation. Cheap enough to read every frame: the value is kept in memory
/// and updated by `save_preferences`.
pub fn working_animation() -> WorkingAnimation {
    match WORKING_ANIMATION_CACHE.load(std::sync::atomic::Ordering::Relaxed) {
        0 => WorkingAnimation::Drive,
        1 => WorkingAnimation::Bloom,
        _ => {
            let animation = load_preferences().working_animation;
            WORKING_ANIMATION_CACHE.store(working_animation_code(animation), std::sync::atomic::Ordering::Relaxed);
            animation
        }
    }
}

#[cfg(test)]
mod tests;
