//! Open files as code editors: syntax colors, line numbers, dirty marks, save.

mod ai_actions;
mod agent_flash;
mod atomic_write;
mod breakpoint_gutter;
mod test_gutter;
mod process_limit;
mod text_encoding;
mod bookmarks;
mod bracket_colors;
mod bracket_jump;
mod breadcrumbs;
mod cursor_lines;
mod diagnostic_lens;
mod disk_conflict_bar;
mod disk_snippets;
mod syntax_selection;
mod select_all_occurrences;
mod emmet;
mod embedded_regions;
mod emmet_abbreviation;
mod emmet_wrap;
mod fold_commands;
mod format_selection;
mod formatter;
mod stdin_formatters;
mod tree_symbols;
mod code_action_bulb;
mod git_marks;
mod host_actions;
mod host_edits;
mod host_editors;
mod host_format;
mod host_hints;
mod host_inline;
mod host_language;
mod host_language_convert;
mod host_symbols;
mod host_link;
mod host_start;
mod host_sync;
mod quick_diff;
mod sticky_scroll;
mod indent_detect;
mod inlay_requests;
mod inline_ai;
mod inline_diff;
mod language;
mod line_commands;
mod lsp_bridge;
mod markdown_view;
mod minimap;
mod nav_history;
mod occurrence_highlight;
mod diagnostic_jump;
mod path_links;
mod peek_definition;
mod prettier;
pub mod recovery;
mod hierarchy;
mod references;
mod rulers;
mod rename_preview;
mod side_preview;
mod signature_help;
mod split_sync;
mod search_editor;
mod sql_completion;
mod sql_run;
mod split_view;
mod textmate_highlighter;
mod vscode_languages;
mod status;
mod suggestions;
mod tab_state;
mod symbol_actions;
pub mod symbols;
mod text_edits;
pub mod workspace_symbols;

pub use ai_actions::{FORMAT_GROUPS, format_group};
pub use media_view::set_covers as set_media_covers;
pub use breakpoint_gutter::EditorPaneEvent;
pub use test_gutter::{GutterTest, TestMarkState};
pub use inline_ai::AiEditRequest;
pub use line_commands::{
    CopyLinesDown, CopyLinesUp, DeleteLines, InsertLineAbove, JoinLines, MoveLinesDown, MoveLinesUp, SortLinesAscending, SortLinesDescending, ToggleBlockComment, ToggleLineComment, TransformToLowercase,
    TransformToUppercase, TrimTrailingWhitespace,
};
pub use bookmarks::{ClearBookmarks, NextBookmark, PreviousBookmark, ToggleBookmark};
pub use bracket_jump::{GoToBracket, SelectToBracket};
pub use emmet_wrap::WrapWithAbbreviation;
pub use format_selection::FormatSelection;
pub use peek_definition::PeekDefinition;
pub use sql_completion::{SqlSchema, set_sql_schema_loader};
pub use sql_run::RunSql;
pub use search_editor::SearchResultFile;
pub use inline_diff::ShowChangesInline;
pub use fold_commands::{Fold, FoldAll, FoldLevel1, FoldLevel2, FoldLevel3, FoldLevel4, FoldLevel5, FoldRecursively, Unfold, UnfoldAll, UnfoldRecursively};
pub use split_view::SplitDirection;
pub use breadcrumbs::folder_files_menu;
pub use pane_encoding::{EncodingChoice, encoding_choices};
pub use vscode_languages::register_language_settings as register_vscode_language_settings;
pub use status::{EditorStatus, FileProblems, Problem, ProblemSeverity, language_label};

use gpui_component::input::{Copy, Cut, Editor, EditorState, GoToDefinition, IndentInline, InputEvent, Paste, SelectAll, ShowCompletions, TabSize, ToggleCodeActions};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenu};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use host_format::FormatPurpose;
use lsp_bridge::SharedPath;
use references::{ReferenceList, render_references};
use symbol_actions::RenameBox;
use lsp_client::{LspClient, LspManager, ServerInfo};
use lsp_types::Position;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const MAX_FILE_BYTES: u64 = 5 * 1024 * 1024;
/// Files above MAX_FILE_BYTES open read-only; above this they do not open at all.
const HARD_FILE_LIMIT: u64 = 50 * 1024 * 1024;
/// Above this a file opens read-only for good: no "Open anyway", and no second copy of the text is kept.
pub const VERY_LARGE_FILE_BYTES: u64 = 20 * 1024 * 1024;
const IDLE_CHECK: Duration = Duration::from_secs(60);
const SYNC_DELAY: Duration = Duration::from_millis(150);
const DIAGNOSTICS_POLL: Duration = Duration::from_millis(300);
const MARKDOWN_WATCH: Duration = Duration::from_secs(2);
const FILE_WATCH: Duration = Duration::from_secs(5);
/// After a save stopped by a change on disk, this long a second save overwrites the file.
const OVERWRITE_CONFIRM_WINDOW: Duration = Duration::from_secs(10);
const EDITOR_KEY_CONTEXT: &str = "Input && mode == editor";

actions!(editor_pane, [DuplicateSelection, AddNextOccurrence, SelectAllOccurrences, AddCursorAbove, AddCursorBelow, AskAiAboutSelection, FindAllReferences, ShowCallers, ShowTypeHierarchy, InlineAiEdit, ExpandSelection, ShrinkSelection, GoBack, GoForward, NextProblem, PreviousProblem, NextChange, PreviousChange, ShowNextChange, ShowPreviousChange, ShowChange, RevertChange, ToggleBreakpointAtCursor]);

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys(default_bindings());
}

/// The editor's own shortcuts (Mirai's shortcut check reads these too).
pub fn default_bindings() -> Vec<KeyBinding> {
    vec![
        KeyBinding::new("ctrl-d", AddNextOccurrence, Some(EDITOR_KEY_CONTEXT)),
        KeyBinding::new("ctrl-shift-l", SelectAllOccurrences, Some(EDITOR_KEY_CONTEXT)),
        // VS Code on Windows: Shift+Alt+Up/Down copies lines, Ctrl+Alt+Up/Down adds cursors.
        KeyBinding::new("shift-alt-up", CopyLinesUp, Some(EDITOR_KEY_CONTEXT)),
        KeyBinding::new("shift-alt-down", CopyLinesDown, Some(EDITOR_KEY_CONTEXT)),
        KeyBinding::new("ctrl-/", ToggleLineComment, Some(EDITOR_KEY_CONTEXT)),
        KeyBinding::new("shift-alt-a", ToggleBlockComment, Some(EDITOR_KEY_CONTEXT)),
        KeyBinding::new("alt-up", MoveLinesUp, Some(EDITOR_KEY_CONTEXT)),
        KeyBinding::new("alt-down", MoveLinesDown, Some(EDITOR_KEY_CONTEXT)),
        KeyBinding::new("ctrl-shift-k", DeleteLines, Some(EDITOR_KEY_CONTEXT)),
        KeyBinding::new("ctrl-shift-enter", InsertLineAbove, Some(EDITOR_KEY_CONTEXT)),
        KeyBinding::new("ctrl-k ctrl-x", TrimTrailingWhitespace, Some(EDITOR_KEY_CONTEXT)),
        KeyBinding::new("ctrl-alt-up", AddCursorAbove, Some(EDITOR_KEY_CONTEXT)),
        KeyBinding::new("ctrl-alt-down", AddCursorBelow, Some(EDITOR_KEY_CONTEXT)),
        KeyBinding::new("shift-alt-right", ExpandSelection, Some(EDITOR_KEY_CONTEXT)),
        KeyBinding::new("shift-alt-left", ShrinkSelection, Some(EDITOR_KEY_CONTEXT)),
        KeyBinding::new("ctrl-shift-alt-d", DuplicateSelection, Some(EDITOR_KEY_CONTEXT)),
        KeyBinding::new("ctrl-i", InlineAiEdit, Some(EDITOR_KEY_CONTEXT)),
        // F12 is Mirai's "Go to definition" command (workspace keymap), which users can rebind.
        KeyBinding::new("ctrl-space", ShowCompletions, Some(EDITOR_KEY_CONTEXT)),
        KeyBinding::new("alt-left", GoBack, Some(EDITOR_KEY_CONTEXT)),
        KeyBinding::new("alt-right", GoForward, Some(EDITOR_KEY_CONTEXT)),
        KeyBinding::new("f8", NextProblem, Some(EDITOR_KEY_CONTEXT)),
        KeyBinding::new("shift-f8", PreviousProblem, Some(EDITOR_KEY_CONTEXT)),
        // F9 toggles a breakpoint on the cursor line, as in VS Code.
        KeyBinding::new("f9", ToggleBreakpointAtCursor, Some(EDITOR_KEY_CONTEXT)),
        // Git changes, as in VS Code: Alt+F5 moves to a change, Alt+F3 also shows what HEAD had there.
        KeyBinding::new("alt-f5", NextChange, Some(EDITOR_KEY_CONTEXT)),
        KeyBinding::new("shift-alt-f5", PreviousChange, Some(EDITOR_KEY_CONTEXT)),
        KeyBinding::new("alt-f3", ShowNextChange, Some(EDITOR_KEY_CONTEXT)),
        KeyBinding::new("shift-alt-f3", ShowPreviousChange, Some(EDITOR_KEY_CONTEXT)),
        KeyBinding::new("ctrl-shift-\\", GoToBracket, Some(EDITOR_KEY_CONTEXT)),
        KeyBinding::new("ctrl-k ctrl-f", FormatSelection, Some(EDITOR_KEY_CONTEXT)),
        KeyBinding::new("alt-f12", PeekDefinition, Some(EDITOR_KEY_CONTEXT)),
        // Bookmarks, as in VS Code's Bookmarks extension.
        KeyBinding::new("ctrl-alt-k", ToggleBookmark, Some(EDITOR_KEY_CONTEXT)),
        KeyBinding::new("ctrl-alt-l", NextBookmark, Some(EDITOR_KEY_CONTEXT)),
        KeyBinding::new("ctrl-alt-j", PreviousBookmark, Some(EDITOR_KEY_CONTEXT)),
        // Folding, as in VS Code.
        KeyBinding::new("ctrl-shift-[", Fold, Some(EDITOR_KEY_CONTEXT)),
        KeyBinding::new("ctrl-shift-]", Unfold, Some(EDITOR_KEY_CONTEXT)),
        KeyBinding::new("ctrl-k ctrl-[", FoldRecursively, Some(EDITOR_KEY_CONTEXT)),
        KeyBinding::new("ctrl-k ctrl-]", UnfoldRecursively, Some(EDITOR_KEY_CONTEXT)),
        KeyBinding::new("ctrl-k ctrl-0", FoldAll, Some(EDITOR_KEY_CONTEXT)),
        KeyBinding::new("ctrl-k ctrl-j", UnfoldAll, Some(EDITOR_KEY_CONTEXT)),
        KeyBinding::new("ctrl-k ctrl-1", FoldLevel1, Some(EDITOR_KEY_CONTEXT)),
        KeyBinding::new("ctrl-k ctrl-2", FoldLevel2, Some(EDITOR_KEY_CONTEXT)),
        KeyBinding::new("ctrl-k ctrl-3", FoldLevel3, Some(EDITOR_KEY_CONTEXT)),
        KeyBinding::new("ctrl-k ctrl-4", FoldLevel4, Some(EDITOR_KEY_CONTEXT)),
        KeyBinding::new("ctrl-k ctrl-5", FoldLevel5, Some(EDITOR_KEY_CONTEXT)),
    ]
}

/// The editor's right-click menu, styled like Mirai's other menus, with each item's shortcut.
fn editor_menu(menu: PopupMenu, focus_handle: FocusHandle, read_only: bool) -> PopupMenu {
    ui::picker_menu(menu)
        .action_context(focus_handle)
        .menu("Go to Definition", Box::new(GoToDefinition))
        .menu("Peek Definition", Box::new(PeekDefinition))
        .menu("Find All References", Box::new(FindAllReferences))
        .menu("Show Callers", Box::new(ShowCallers))
        .menu("Show Type Hierarchy", Box::new(ShowTypeHierarchy))
        .menu_with_disabled("Show Code Actions", Box::new(ToggleCodeActions), read_only)
        .separator()
        .menu_with_disabled("Cut", Box::new(Cut), read_only)
        .menu("Copy", Box::new(Copy))
        .menu_with_disabled("Paste", Box::new(Paste), read_only)
        .menu_with_disabled("Duplicate", Box::new(DuplicateSelection), read_only)
        .menu_with_disabled("Ask AI about selection", Box::new(AskAiAboutSelection), read_only)
        .menu_with_disabled("Edit selection with AI", Box::new(InlineAiEdit), read_only)
        .separator()
        .menu_with_disabled("Show Change", Box::new(ShowChange), read_only)
        .menu_with_disabled("Revert Change", Box::new(RevertChange), read_only)
        .menu_with_disabled("Show All Changes Inline", Box::new(ShowChangesInline), read_only)
        .separator()
        .menu("Select All", Box::new(SelectAll))
}

/// What floats over the editor: the rename box or the list of references.
enum Overlay {
    Rename(RenameBox),
    References(ReferenceList),
    AiPrompt(inline_ai::AiPromptBox),
    Wrap(emmet_wrap::WrapBox),
}

struct ServerLink {
    client: Arc<LspClient>,
    language_id: &'static str,
    /// A .php template's HTML server (see embedded_regions.rs).
    html: Option<lsp_bridge::HtmlCompanion>,
}

pub struct OpenFile {
    path: PathBuf,
    server_path: SharedPath,
    editor: Entity<EditorState>,
    server: Option<ServerLink>,
    shown_diagnostics: u64,
    /// Extension completion / hover / definition are installed on the editor.
    host_features: bool,
    _sync_task: Task<()>,
    saved_text: String,
    dirty: bool,
    read_only: bool,
    bracket_colors: Option<gpui_component::input::TextDecorationCollection>,
    /// Matched bracket pairs from the last bracket scan, and the pair whose guide is showing.
    bracket_guide: bracket_guide::BracketGuide,
    /// Soft marks on the other uses of the word under the caret.
    occurrences: occurrence_highlight::Occurrences,
    /// The file's own indentation (size, tabs), when it shows one.
    indent: Option<(usize, bool)>,
    /// Bookmarked lines (Ctrl+Alt+K).
    bookmarks: bookmarks::Bookmarks,
    /// Linked tag editing: the HTML tag name being renamed and its partner.
    linked_tag: Option<linked_tags::LinkedSession>,
    git: git_marks::GitState,
    /// Text length after the last change: one more byte means a single typed character.
    last_length: usize,
    /// A preview tab (single click in the tree): the next preview replaces it until you edit or keep it.
    preview: bool,
    /// Pinned tabs stay at the left and have no close button.
    pinned: bool,
    /// Over 5 MB: read-only, no highlighting, no language server, until "Open anyway".
    large_readonly: bool,
    /// Over 20 MB: read-only for good; `saved_text` stays empty to save memory.
    very_large: bool,
    /// Many lines or bytes: no soft wrap, minimap, bracket colours or sticky lines, so typing stays fast.
    heavy: bool,
    /// Still being read on a background thread: the tab shows "Loading…".
    loading: bool,
    /// The "Loading…" note shows only when the read is slow, so fast opens never flash it.
    loading_note_shown: bool,
    /// Where the caret goes once a loading file arrives.
    pending_position: Option<Position>,
    bracket_task: Task<()>,
    /// Debounced inlay hint request, replaced on each edit.
    inlay_task: Task<()>,
    /// When the text last changed, for auto-save after a delay.
    edited_at: Option<Instant>,
    /// Markdown shown rendered instead of as text (plan files start this way).
    markdown_view: bool,
    /// Non-text media or hex preview entity (`crates/media_view`).
    media: Option<Entity<media_view::MediaView>>,
    /// Keeps the `MediaEvent` subscription alive for the tab's lifetime.
    _media_sub: Option<Subscription>,
    /// The file's modified time when last read, so a rendered plan picks up an agent's edits.
    seen_modified: Option<std::time::SystemTime>,
    /// How the file is encoded on disk (BOM, UTF-16), so a save writes it back the same way.
    encoding: TextEncoding,
    /// Counts every edit, so caches (the minimap) notice changes that keep the text length.
    revision: u64,
    agent_flash: agent_flash::AgentFlash,
    /// This file in the extension host; None until the host runs, or when the file is not synced.
    host_doc: Option<host_link::HostDoc>,
    _subscription: Subscription,
    _cursor_watch: Subscription,
}

impl OpenFile {
    pub fn is_preview(&self) -> bool {
        self.preview
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub(crate) fn is_media(&self) -> bool {
        self.media.is_some()
    }
}

impl Drop for OpenFile {
    fn drop(&mut self) {
        if let Some(server) = &self.server {
            server.client.close_document(&self.path);
            if let Some(html) = &server.html {
                html.client.close_document(&html.path);
            }
        }
    }
}

pub struct EditorPane {
    files: Vec<OpenFile>,
    active: usize,
    servers: LspManager,
    project_root: PathBuf,
    notice: Option<String>,
    diagnostics_task: Option<Task<()>>,
    idle_task: Option<Task<()>>,
    soft_wrap: bool,
    tab_size: usize,
    show_whitespace: bool,
    preview_tabs: bool,
    minimap: minimap::MinimapCache,
    format_on_save: bool,
    format_languages: HashMap<String, bool>,
    minimap_on: bool,
    last_status: Option<EditorStatus>,
    problem_counts: (usize, usize),
    overlay: Option<Overlay>,
    symbol_task: Option<Task<()>>,
    markdown_watch: Option<Task<()>>,
    markdown_changed_on_disk: bool,
    file_watch: Option<Task<()>>,
    /// Paths of files changed on disk (by an agent) that need reloading on the next render.
    files_changed_on_disk: Vec<PathBuf>,
    /// Files with unsaved edits that also changed on disk: the conflict bar offers Reload or Keep mine.
    disk_conflicts: Vec<PathBuf>,
    /// A manual save stopped by a change on disk: saving that file again before this time overwrites it.
    overwrite_armed: Option<(PathBuf, Instant)>,
    /// Search result tabs: what each result line read when the tab was made.
    search_docs: HashMap<PathBuf, search_editor::SearchDoc>,
    /// The red and green tints of open "changes" tabs.
    inline_diffs: HashMap<EntityId, inline_diff::DiffTints>,
    last_recovery_save: HashMap<PathBuf, Instant>,
    /// Hot exit: unsaved text from the last session, put back into its tab once the file finishes loading.
    recovered: HashMap<PathBuf, String>,
    /// Breadcrumb symbols for (file, cursor line), worked out only when either changes.
    crumb_symbols: Option<(PathBuf, u32, Vec<String>)>,
    /// Parameter hint shown above the caret: (editor it belongs to, what it shows).
    signature: Option<(EntityId, signature_help::SignatureView)>,
    inline_blame: bool,
    /// Text area bounds (minimap excluded) from the last frame, for clipping inline blame.
    text_area: Rc<std::cell::Cell<Bounds<Pixels>>>,
    sticky_scroll: bool,
    /// Path of the open file shown in the second (split) pane.
    split: Option<PathBuf>,
    split_mirror: Option<split_sync::SplitMirror>,
    split_layout: split_view::SplitLayout,
    /// Paths of closed tabs, newest last, for Ctrl+Shift+T.
    closed_paths: Vec<PathBuf>,
    ai_request: Option<AiEditRequest>,
    side_preview: side_preview::SidePreview,
    /// The shown markdown tab's text, copied out of the editor once per edit instead of once per frame.
    markdown_text: std::cell::RefCell<Option<(EntityId, SharedString)>>,
    syntax_selection: syntax_selection::SelectionHistory,
    nav_history: nav_history::NavHistory,
    /// True while Go Back / Go Forward moves the caret, so that move is not recorded.
    navigating: bool,
    /// The git change popup (what HEAD had, with Revert), when open.
    change_peek: Option<quick_diff::ChangePeek>,
    /// VS Code's extension host, started the first time a file it can format opens.
    host: host_link::HostLink,
    options: editor_options::EditorOptions,
    /// Breakpoint lines per file and the debugger's paused line, drawn in the gutter.
    breakpoints: breakpoint_gutter::BreakpointGutter,
    tests: test_gutter::TestGutter,
    /// A font size a Ctrl + wheel zoom chose; the window saves it as the setting.
    requested_font_size: Option<f32>,
    /// Error lens: a line's problem text also shown after the line. Off by default; the text shows on hover.
    error_lens: bool,
}

fn modified_time(path: &Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(path).and_then(|metadata| metadata.modified()).ok()
}

impl EditorPane {
    pub fn new() -> Self {
        Self {
            files: Vec::new(),
            active: 0,
            servers: LspManager::new(),
            project_root: PathBuf::new(),
            crumb_symbols: None,
            syntax_selection: Default::default(),
            nav_history: Default::default(),
            navigating: false,
            change_peek: None,
            host: Default::default(),
            options: Default::default(),
            breakpoints: Default::default(),
            tests: Default::default(),
            requested_font_size: None,
            error_lens: false,
            signature: None,
            inline_blame: true,
            text_area: Rc::new(std::cell::Cell::new(Bounds::default())),
            sticky_scroll: true,
            split: None,
            split_mirror: None,
            split_layout: Default::default(),
            closed_paths: Vec::new(),
            ai_request: None,
            side_preview: Default::default(),
            markdown_text: Default::default(),
            notice: None,
            diagnostics_task: None,
            idle_task: None,
            soft_wrap: true,
            tab_size: 4,
            show_whitespace: false,
            preview_tabs: true,
            minimap: Default::default(),
            format_on_save: true,
            format_languages: HashMap::new(),
            minimap_on: true,
            last_status: None,
            problem_counts: (0, 0),
            overlay: None,
            symbol_task: None,
            markdown_watch: None,
            markdown_changed_on_disk: false,
            file_watch: None,
            files_changed_on_disk: Vec::new(),
            disk_conflicts: Vec::new(),
            overwrite_armed: None,
            search_docs: HashMap::new(),
            inline_diffs: HashMap::new(),
            last_recovery_save: HashMap::new(),
            recovered: HashMap::new(),
        }
    }

    /// Running language servers, for Settings → Language servers.
    pub fn lsp_servers(&self) -> Vec<ServerInfo> {
        self.servers.running()
    }

    pub fn workspace_symbol_context(&self) -> workspace_symbols::WorkspaceSymbolContext {
        workspace_symbols::WorkspaceSymbolContext { root: self.project_root.clone(), clients: self.servers.running_clients(&self.project_root) }
    }

    /// Ends every language server and waits briefly for them; called when the app quits.
    pub fn stop_language_servers(&mut self) {
        self.servers.stop_all();
        self.host.stop();
    }

    pub fn set_project_root(&mut self, root: PathBuf) {
        if root != self.project_root {
            self.servers.stop_unused_outside(&root);
        }
        self.project_root = root;
    }

    /// Language groups (rust, php, typescript, python, css, html, json) that get no language server.
    pub fn set_lsp_disabled(&mut self, languages: Vec<String>) {
        self.servers.set_disabled(languages);
    }

    /// Long lines wrap at the pane edge when on (Settings → Appearance).
    pub fn set_soft_wrap(&mut self, wrap: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.soft_wrap = wrap;
        for file in &self.files {
            let file_wrap = wrap && !file.heavy;
            file.editor.update(cx, |editor, cx| editor.set_soft_wrap(file_wrap, window, cx));
        }
        self.split_mirror = None;
        cx.notify();
    }

    pub fn soft_wrap(&self) -> bool {
        self.soft_wrap
    }

    pub fn tab_size(&self) -> usize {
        self.tab_size
    }

    pub fn show_whitespace(&self) -> bool {
        self.show_whitespace
    }

    pub fn preview_tabs(&self) -> bool {
        self.preview_tabs
    }

    /// Saved editor options, before any file opens.
    pub fn set_initial_options(&mut self, tab_size: usize, show_whitespace: bool, preview_tabs: bool) {
        self.tab_size = tab_size;
        self.show_whitespace = show_whitespace;
        self.preview_tabs = preview_tabs;
    }

    pub fn set_tab_size(&mut self, tab_size: usize, cx: &mut Context<Self>) {
        self.tab_size = tab_size;
        self.apply_tab_size(cx);
        cx.notify();
    }

    pub fn set_show_whitespace(&mut self, show: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.show_whitespace = show;
        for file in &self.files {
            file.editor.update(cx, |editor, cx| editor.set_show_whitespaces(show, window, cx));
        }
        cx.notify();
    }

    pub fn set_preview_tabs(&mut self, on: bool, cx: &mut Context<Self>) {
        self.preview_tabs = on;
        if !on {
            self.files.iter_mut().for_each(|file| file.preview = false);
        }
        cx.notify();
    }

    /// Double-click on a preview tab: keep it open.
    pub fn keep_open(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(file) = self.files.get_mut(index) {
            file.preview = false;
            cx.notify();
        }
    }

    pub fn move_tab(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        if self.files.get(from).map(|file| file.pinned) != self.files.get(to).map(|file| file.pinned) {
            return;
        }
        self.active = ui::reorder_tabs(&mut self.files, self.active, from, to);
        cx.notify();
    }

    pub fn set_soft_wrap_initial(&mut self, wrap: bool) {
        self.soft_wrap = wrap;
    }

    /// Run Prettier after each save when the project (or npm global) has it.
    pub fn set_format_on_save(&mut self, on: bool) {
        self.format_on_save = on;
    }

    /// A one-line note for the status bar (a missing language server); given out once.
    pub fn take_notice(&mut self) -> Option<String> {
        self.notice.take()
    }

    /// "LSP: rust-analyzer" for the shown file, "LSP: none" otherwise.
    pub fn lsp_label(&self) -> String {
        let server = self.files.get(self.active).and_then(|file| file.server.as_ref()).filter(|server| server.client.is_alive());
        format!("LSP: {}", server.map_or("none", |server| server.client.name()))
    }

    pub fn files(&self) -> &[OpenFile] {
        &self.files
    }

    pub fn active_index(&self) -> usize {
        self.active
    }

    pub fn has_files(&self) -> bool {
        !self.files.is_empty()
    }

    /// Hides native WebView2 child windows (PDF/video) when the editor pane is not visible.
    pub fn hide_media_overlays(&mut self, cx: &mut Context<Self>) {
        for file in &self.files {
            if let Some(media) = &file.media {
                media.update(cx, |media, _| media.set_inactive());
            }
        }
    }
}

pub mod editor_options;
mod save_cleanup;
mod pane_encoding;
mod pane_opening;
mod pane_watchers;
mod pane_saving;
mod pane_editing;
mod pane_file_ops;
mod pane_file_reading;
mod hot_exit;
mod bracket_guide;
mod linked_tags;
mod pane_render;
mod pane_actions;
use pane_file_reading::*;
use pane_watchers::is_outside_change;
use text_encoding::TextEncoding;
