//! Thread history on disk: one small JSON file, written atomically.

use anyhow::Result;
use std::path::PathBuf;

use crate::thread::SavedThread;

fn home_folder() -> PathBuf {
    paths::mirai_dir()
}

fn store_path() -> PathBuf {
    paths::threads_file()
}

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
    /// Short UI sounds. Off by default.
    #[serde(default)]
    pub ui_sounds: bool,
    /// UI sound volume 0-100; None = 60.
    #[serde(default)]
    pub ui_volume: Option<u8>,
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
    /// Agent id new threads start on.
    #[serde(default)]
    pub default_agent: String,
    /// Keep agents ready is on unless this is set (a new default-on switch).
    #[serde(default)]
    pub keep_agents_ready_off: bool,
    /// "Attach project outline to new threads" is on unless this is set.
    #[serde(default)]
    pub repo_map_off: bool,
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
    /// Theme names for dark and light mode (empty = One Dark / One Light).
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
    /// Ctrl + mouse wheel changes the editor font size.
    #[serde(default)]
    pub mouse_wheel_zoom: bool,
    #[serde(default)]
    pub git_autofetch: bool,
    /// Seconds between automatic fetches; 0 = 180.
    #[serde(default)]
    pub git_autofetch_seconds: u32,
    /// "sharp" (default, empty too), "soft" or "round".
    #[serde(default)]
    pub ui_corners: String,
    /// Corner radius in px that overrides `ui_corners`; None = follow the corner choice.
    #[serde(default)]
    pub ui_radius: Option<f32>,
}

/// The loader drawn under a running thread.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WorkingAnimation {
    /// The 3x3 chevron sweep.
    #[default]
    Drive,
    /// The Mirai mark: sparkles light up one by one.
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

/// The last parsed preferences and the file time they came from. Drawing code reads preferences often, so
/// the file is parsed again only when its time changes (another process or a hand edit).
static PREFERENCES_CACHE: std::sync::Mutex<Option<(PathBuf, Option<std::time::SystemTime>, Preferences)>> = std::sync::Mutex::new(None);

pub(crate) fn preferences_path() -> PathBuf {
    home_folder().join("preferences.json")
}

fn file_time(path: &std::path::Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(path).and_then(|meta| meta.modified()).ok()
}

/// The file is checked for outside edits at most this often; the UI asks for preferences many times a frame.
const PREFERENCES_RECHECK: std::time::Duration = std::time::Duration::from_millis(250);
static PREFERENCES_CHECKED_AT: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);

fn preferences_checked_recently() -> bool {
    let mut checked_at = PREFERENCES_CHECKED_AT.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if checked_at.is_some_and(|time| time.elapsed() < PREFERENCES_RECHECK) {
        return true;
    }
    *checked_at = Some(std::time::Instant::now());
    false
}

pub fn load_preferences() -> Preferences {
    if preferences_checked_recently()
        && let Some((_, _, preferences)) = PREFERENCES_CACHE.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).as_ref()
    {
        return preferences.clone();
    }
    let path = preferences_path();
    let modified = file_time(&path);
    let mut cache = PREFERENCES_CACHE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some((cached_path, cached_time, preferences)) = cache.as_ref()
        && *cached_path == path
        && *cached_time == modified
    {
        return preferences.clone();
    }
    let mut preferences = read_preferences_file(&path);
    migrate_keep_ready(&mut preferences);
    *cache = Some((path, modified, preferences.clone()));
    preferences
}

/// Missing file: defaults. Unparsable file: defaults, and the file is kept aside instead of being overwritten.
fn read_preferences_file(path: &std::path::Path) -> Preferences {
    let Ok(text) = std::fs::read_to_string(path) else { return Preferences::default() };
    serde_json::from_str(&text).unwrap_or_else(|_| {
        quarantine_corrupt_file(path);
        Preferences::default()
    })
}

/// The old "Keep ready" accounts become "Keep warm" accounts; the old list is emptied so the next save drops it.
fn migrate_keep_ready(preferences: &mut Preferences) {
    for account_id in std::mem::take(&mut preferences.keep_ready_accounts) {
        if !preferences.keep_warm_accounts.contains(&account_id) {
            preferences.keep_warm_accounts.push(account_id);
        }
    }
}

static PREFERENCES_REVISION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Goes up on every save of the preferences, so a window can tell cheaply that something changed.
pub fn preferences_revision() -> u64 {
    PREFERENCES_REVISION.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn save_preferences(preferences: &Preferences) {
    PREFERENCES_REVISION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    WORKING_ANIMATION_CACHE.store(working_animation_code(preferences.working_animation), std::sync::atomic::Ordering::Relaxed);
    let folder = home_folder();
    if std::fs::create_dir_all(&folder).is_ok() {
        let path = preferences_path();
        let Ok(bytes) = serde_json::to_vec_pretty(preferences) else { return };
        if let Err(error) = paths::safe_file::atomic_write(&path, &bytes) {
            eprintln!("mirai: could not save preferences: {error}");
        }
        let mut cache = PREFERENCES_CACHE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        *cache = Some((path.clone(), file_time(&path), preferences.clone()));
        drop(cache);
        crate::user_settings::json_file::write_for(preferences);
    }
}

/// Moves an unreadable file aside as `<name>.damaged-<unix seconds>` so a later save cannot overwrite it.
fn quarantine_corrupt_file(path: &std::path::Path) {
    match paths::safe_file::quarantine_damaged(path) {
        Some(damaged_path) => eprintln!("{} could not be read; kept as {}", path.display(), damaged_path.display()),
        None => eprintln!("{} could not be read and could not be moved aside", path.display()),
    }
}

fn read_threads_file(path: &std::path::Path) -> Option<Result<Vec<SavedThread>, ()>> {
    let text = std::fs::read_to_string(path).ok()?;
    Some(serde_json::from_str(&text).map_err(|_| ()))
}

/// The threads in `path`. An unparsable file is moved aside and the `.bak` copy is tried instead.
fn load_threads_file(path: &std::path::Path) -> Vec<SavedThread> {
    match read_threads_file(path) {
        Some(Ok(threads)) => threads,
        None => Vec::new(),
        Some(Err(())) => {
            quarantine_corrupt_file(path);
            read_threads_file(&path.with_extension("json.bak")).and_then(Result::ok).unwrap_or_default()
        }
    }
}

fn is_valid_json_list(path: &std::path::Path) -> bool {
    std::fs::read(path).is_ok_and(|bytes| serde_json::from_slice::<Vec<serde::de::IgnoredAny>>(&bytes).is_ok())
}

pub fn load() -> Vec<SavedThread> {
    let path = store_path();
    let mut threads = load_threads_file(&path);
    let file_time = std::fs::metadata(&path).and_then(|meta| meta.modified()).ok().map(crate::thread::unix_seconds).unwrap_or(0);
    for thread in threads.iter_mut().filter(|thread| thread.last_active_unix == 0) {
        thread.last_active_unix = file_time;
    }
    threads
}

pub fn save(threads: &[SavedThread]) -> Result<()> {
    let path = store_path();
    // Keep the last non-empty list, so a bad run can never erase every thread for good.
    // A file that is not a valid list never replaces the backup.
    let previous_has_content = std::fs::metadata(&path).is_ok_and(|meta| meta.len() > 2);
    if previous_has_content && is_valid_json_list(&path) {
        let _ = std::fs::copy(&path, path.with_extension("json.bak"));
    }
    paths::safe_file::atomic_write(&path, &serde_json::to_vec_pretty(threads)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch_folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("mirai-store-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn files_named(folder: &std::path::Path, prefix: &str) -> usize {
        std::fs::read_dir(folder).unwrap().flatten().filter(|entry| entry.file_name().to_string_lossy().starts_with(prefix)).count()
    }

    #[test]
    fn a_corrupt_threads_file_is_kept_aside_and_the_backup_is_used() {
        let folder = scratch_folder("corrupt");
        let path = folder.join("threads.json");
        std::fs::write(&path, "{ not json").unwrap();
        std::fs::write(path.with_extension("json.bak"), "[]").unwrap();
        assert!(load_threads_file(&path).is_empty());
        assert!(!path.exists());
        assert_eq!(files_named(&folder, "threads.json.damaged-"), 1);
        assert_eq!(std::fs::read_to_string(path.with_extension("json.bak")).unwrap(), "[]");
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_missing_threads_file_loads_empty_and_creates_nothing() {
        let folder = scratch_folder("missing");
        assert!(load_threads_file(&folder.join("threads.json")).is_empty());
        assert_eq!(files_named(&folder, "threads.json"), 0);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn only_valid_json_lists_may_become_the_backup() {
        let folder = scratch_folder("valid");
        let path = folder.join("threads.json");
        std::fs::write(&path, "[{\"a\":1}]").unwrap();
        assert!(is_valid_json_list(&path));
        std::fs::write(&path, "[{\"a\":").unwrap();
        assert!(!is_valid_json_list(&path));
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn keep_ready_choices_move_into_keep_warm_without_duplicates() {
        let mut preferences = Preferences { keep_warm_accounts: vec!["a".into()], keep_ready_accounts: vec!["a".into(), "b".into()], ..Default::default() };
        migrate_keep_ready(&mut preferences);
        assert_eq!(preferences.keep_warm_accounts, vec!["a".to_string(), "b".to_string()]);
        assert!(preferences.keep_ready_accounts.is_empty());
    }
}
