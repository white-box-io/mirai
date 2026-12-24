//! Keyboard shortcuts and the list of commands the command palette shows. The defaults live in the table below;
//! `~/.mirai/keybindings.json` (VS Code's format) can add keys, and "-command" entries take defaults away.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use gpui_kit::component::WindowExt as _;
use gpui_kit::*;
use keymap_core::{DefaultBinding, Source};

use crate::{MiraiWindow, SettingsTab};

pub(crate) mod extensions;

actions!(
    mirai,
    [NewThread, OpenSettings, OpenAccounts, OpenUsage, OpenDatabase, OpenTodo, OpenBrain, OpenExtensions, QueuePrompt, ImprovePrompt, OpenCommandPalette, ShowShortcuts, FocusSearch, FocusComposer, ToggleClaudePanel, ToggleChatPanel, ShowSourceControl, ToggleTheme, ShowThread, ToggleProjectPanel, ToggleSidebar, SaveFile, CloseFile, ReopenClosedTab, OpenFileFinder, FocusProjectSearch, ProjectReplace, GoToSymbol, ToggleOutline, GoToLine, ToggleProblems, OpenRecentProjects, GoToDefinitionAtCursor, FindReferences, RenameSymbol, QuickFix, FormatDocument, CycleRecentFile, PreviousThreadTab, ToggleSplit, SplitDown, OpenServerTerminal, DeployChanges, RecordWindow, StopWindowRecording, ReloadKeybindings, OpenKeybindingsFile, RunTask, RunBuildTask, StopTask, StartFromIssue, GoToWorkspaceSymbol, OpenMultiWorkMode]
);

pub const KEY_CONTEXT: &str = "Mirai";

/// Keys a terminal program also uses (Ctrl+G, F2, F12) only work while an editor has focus.
const EDITOR_CONTEXT: &str = "Input && mode == editor";

/// The `when` a default binding in the editor context counts as, so "-command" entries with a `when` can match it.
const EDITOR_WHEN: &str = "editorTextFocus";

/// One palette row: its label, its shortcut (gpui key text) and how to make its action.
pub(crate) struct Command {
    pub label: &'static str,
    /// The id keybindings.json uses, like "mirai.saveFile".
    pub id: String,
    /// The key in force: the user's last key from keybindings.json, else the first default left.
    pub key: Option<SharedString>,
    /// True when `key` comes from keybindings.json.
    pub from_user: bool,
    /// Works only in an open file; the palette hides it when none is shown.
    pub editor_only: bool,
    pub action: fn() -> Box<dyn Action>,
}

/// One row of the default table.
struct Row {
    label: &'static str,
    key: Option<&'static str>,
    context: &'static str,
    action: fn() -> Box<dyn Action>,
}

/// One list feeds both the palette and the key bindings, so the shortcut a row shows is the one that works.
macro_rules! commands {
    ($(($label:expr, $key:expr, $context:expr, $action:expr)),* $(,)?) => {
        fn rows() -> Vec<Row> {
            vec![$(Row { label: $label, key: $key, context: $context, action: || Box::new($action) }),*]
        }
    };
}

commands!(
    ("New thread", Some("ctrl-n"), KEY_CONTEXT, NewThread),
    ("Go to file", Some("ctrl-p"), KEY_CONTEXT, OpenFileFinder),
    ("Switch to recent file (or recent thread when no file is shown)", Some("ctrl-tab"), KEY_CONTEXT, CycleRecentFile),
    ("Previous thread tab", Some("ctrl-shift-tab"), KEY_CONTEXT, PreviousThreadTab),
    ("Split editor right / close split", None, EDITOR_CONTEXT, ToggleSplit),
    ("Split editor down", None, EDITOR_CONTEXT, SplitDown),
    ("Go to line", Some("ctrl-g"), EDITOR_CONTEXT, GoToLine),
    // Line commands; their keys (Ctrl+/, Alt+Up, Shift+Alt+Down, Ctrl+Shift+K, ...) are the editor's own.
    ("Toggle line comment", None, EDITOR_CONTEXT, editor_pane::ToggleLineComment),
    ("Toggle block comment", None, EDITOR_CONTEXT, editor_pane::ToggleBlockComment),
    ("Move line up", None, EDITOR_CONTEXT, editor_pane::MoveLinesUp),
    ("Move line down", None, EDITOR_CONTEXT, editor_pane::MoveLinesDown),
    ("Copy line up", None, EDITOR_CONTEXT, editor_pane::CopyLinesUp),
    ("Copy line down", None, EDITOR_CONTEXT, editor_pane::CopyLinesDown),
    ("Delete line", None, EDITOR_CONTEXT, editor_pane::DeleteLines),
    ("Insert line above", None, EDITOR_CONTEXT, editor_pane::InsertLineAbove),
    ("Join lines", None, EDITOR_CONTEXT, editor_pane::JoinLines),
    ("Sort lines ascending", None, EDITOR_CONTEXT, editor_pane::SortLinesAscending),
    ("Sort lines descending", None, EDITOR_CONTEXT, editor_pane::SortLinesDescending),
    ("Transform to uppercase", None, EDITOR_CONTEXT, editor_pane::TransformToUppercase),
    ("Transform to lowercase", None, EDITOR_CONTEXT, editor_pane::TransformToLowercase),
    ("Trim trailing whitespace", None, EDITOR_CONTEXT, editor_pane::TrimTrailingWhitespace),
    // Folding; keys (Ctrl+Shift+[, Ctrl+K Ctrl+0, ...) are the editor's own.
    ("Fold", None, EDITOR_CONTEXT, editor_pane::Fold),
    ("Unfold", None, EDITOR_CONTEXT, editor_pane::Unfold),
    ("Fold recursively", None, EDITOR_CONTEXT, editor_pane::FoldRecursively),
    ("Unfold recursively", None, EDITOR_CONTEXT, editor_pane::UnfoldRecursively),
    ("Fold all", None, EDITOR_CONTEXT, editor_pane::FoldAll),
    ("Unfold all", None, EDITOR_CONTEXT, editor_pane::UnfoldAll),
    ("Fold level 1", None, EDITOR_CONTEXT, editor_pane::FoldLevel1),
    ("Fold level 2", None, EDITOR_CONTEXT, editor_pane::FoldLevel2),
    ("Fold level 3", None, EDITOR_CONTEXT, editor_pane::FoldLevel3),
    ("Fold level 4", None, EDITOR_CONTEXT, editor_pane::FoldLevel4),
    ("Fold level 5", None, EDITOR_CONTEXT, editor_pane::FoldLevel5),
    ("Go to bracket", None, EDITOR_CONTEXT, editor_pane::GoToBracket),
    ("Select to bracket", None, EDITOR_CONTEXT, editor_pane::SelectToBracket),
    ("Emmet: wrap with abbreviation", None, EDITOR_CONTEXT, editor_pane::WrapWithAbbreviation),
    ("Bookmarks: toggle", None, EDITOR_CONTEXT, editor_pane::ToggleBookmark),
    ("Bookmarks: jump to next", None, EDITOR_CONTEXT, editor_pane::NextBookmark),
    ("Bookmarks: jump to previous", None, EDITOR_CONTEXT, editor_pane::PreviousBookmark),
    ("Bookmarks: clear in this file", None, EDITOR_CONTEXT, editor_pane::ClearBookmarks),
    ("Open recent project", Some("ctrl-alt-r"), KEY_CONTEXT, OpenRecentProjects),
    ("Go to definition", Some("f12"), EDITOR_CONTEXT, GoToDefinitionAtCursor),
    ("Find references", Some("shift-f12"), EDITOR_CONTEXT, FindReferences),
    ("Peek definition", None, EDITOR_CONTEXT, editor_pane::PeekDefinition),
    ("Run SQL (selection or statement)", None, EDITOR_CONTEXT, editor_pane::RunSql),
    ("Show changes inline", None, EDITOR_CONTEXT, editor_pane::ShowChangesInline),
    ("Show callers", Some("shift-alt-h"), EDITOR_CONTEXT, editor_pane::ShowCallers),
    ("Show type hierarchy", None, EDITOR_CONTEXT, editor_pane::ShowTypeHierarchy),
    ("Rename symbol", Some("f2"), EDITOR_CONTEXT, RenameSymbol),
    ("Quick fix", Some("ctrl-."), EDITOR_CONTEXT, QuickFix),
    ("Format document", Some("shift-alt-f"), EDITOR_CONTEXT, FormatDocument),
    ("Format selection", None, EDITOR_CONTEXT, editor_pane::FormatSelection),
    ("Ask AI about selection", None, EDITOR_CONTEXT, editor_pane::AskAiAboutSelection),
    ("Edit selection with AI", None, EDITOR_CONTEXT, editor_pane::InlineAiEdit),
    ("Search in project", Some("ctrl-shift-f"), KEY_CONTEXT, FocusProjectSearch),
    ("Replace in project", Some("ctrl-shift-h"), KEY_CONTEXT, ProjectReplace),
    ("Go to symbol in file", Some("ctrl-shift-o"), EDITOR_CONTEXT, GoToSymbol),
    ("Go to symbol in project", Some("ctrl-t"), KEY_CONTEXT, GoToWorkspaceSymbol),
    ("Toggle outline", None, EDITOR_CONTEXT, ToggleOutline),
    ("Focus message box", Some("ctrl-l"), KEY_CONTEXT, FocusComposer),
    ("Show the open thread", None, KEY_CONTEXT, ShowThread),
    ("Accounts, quotas and limits", Some("ctrl-shift-a"), KEY_CONTEXT, OpenAccounts),
    ("Usage: tokens and cost", Some("ctrl-shift-u"), KEY_CONTEXT, OpenUsage),
    ("Database: query, compare, pull, activity", Some("ctrl-shift-d"), KEY_CONTEXT, OpenDatabase),
    ("Todo and notes", Some("ctrl-alt-t"), KEY_CONTEXT, OpenTodo),
    ("Project brain: map of the project and agent activity", None, KEY_CONTEXT, OpenBrain),
    ("Extensions", Some("ctrl-shift-x"), KEY_CONTEXT, OpenExtensions),
    ("Add message to queue", Some("alt-enter"), KEY_CONTEXT, QueuePrompt),
    ("Improve prompt", Some("ctrl-shift-i"), KEY_CONTEXT, ImprovePrompt),
    ("Open server terminal", None, KEY_CONTEXT, OpenServerTerminal),
    ("Deploy changes…", None, KEY_CONTEXT, DeployChanges),
    ("Record window", None, KEY_CONTEXT, RecordWindow),
    ("Stop recording", None, KEY_CONTEXT, StopWindowRecording),
    ("Toggle problems panel", Some("ctrl-shift-m"), KEY_CONTEXT, ToggleProblems),
    ("Toggle terminal", Some("ctrl-j"), KEY_CONTEXT, ToggleClaudePanel),
    ("Toggle chat panel", Some("ctrl-alt-b"), KEY_CONTEXT, ToggleChatPanel),
    ("Show explorer", Some("ctrl-shift-e"), KEY_CONTEXT, ToggleProjectPanel),
    ("Show source control", Some("ctrl-shift-g"), KEY_CONTEXT, ShowSourceControl),
    ("Toggle side bar", Some("ctrl-b"), KEY_CONTEXT, ToggleSidebar),
    ("Save file", Some("ctrl-s"), KEY_CONTEXT, SaveFile),
    ("Close file tab", Some("ctrl-w"), KEY_CONTEXT, CloseFile),
    ("Reopen closed tab", Some("ctrl-shift-t"), KEY_CONTEXT, ReopenClosedTab),
    ("Toggle light / dark", None, KEY_CONTEXT, ToggleTheme),
    ("Open settings", Some("ctrl-,"), KEY_CONTEXT, OpenSettings),
    ("Command palette", Some("ctrl-shift-p"), KEY_CONTEXT, OpenCommandPalette),
    ("Keyboard shortcuts", None, KEY_CONTEXT, ShowShortcuts),
    ("Open keyboard shortcuts file (keybindings.json)", None, KEY_CONTEXT, OpenKeybindingsFile),
    ("Reload keyboard shortcuts", None, KEY_CONTEXT, ReloadKeybindings),
    ("Run task…", None, KEY_CONTEXT, RunTask),
    ("Run build task", Some("ctrl-shift-b"), KEY_CONTEXT, RunBuildTask),
    ("Stop running task", None, KEY_CONTEXT, StopTask),
    ("Start from GitHub issue…", None, KEY_CONTEXT, StartFromIssue),
    ("Multi work mode: agents on many projects", Some("ctrl-alt-m"), KEY_CONTEXT, OpenMultiWorkMode),
);

/// What the last load of keybindings.json gave: the keys in force for each command id, and what could not be used.
#[derive(Default)]
struct Loaded {
    /// Command id to (key, from the user's file), in binding order.
    keys: HashMap<String, Vec<(String, bool)>>,
    problems: Vec<String>,
}

static LOADED: Mutex<Option<Loaded>> = Mutex::new(None);

/// Where Mirai's own bindings sit in GPUI's keymap, so a reload swaps only them: `[START, START + COUNT)`.
static MIRAI_START: AtomicUsize = AtomicUsize::new(0);
static MIRAI_COUNT: AtomicUsize = AtomicUsize::new(0);

/// "mirai::SaveFile" and "editor_pane::InlineAiEdit" become "mirai.saveFile" and "mirai.inlineAiEdit".
fn command_id(action: &dyn Action) -> String {
    let name = action.name();
    let short = name.rsplit("::").next().unwrap_or(name);
    let mut letters = short.chars();
    match letters.next() {
        Some(first) => format!("mirai.{}{}", first.to_lowercase(), letters.as_str()),
        None => format!("mirai.{short}"),
    }
}

/// The keystrokes of a key text, one per chord ("ctrl-k ctrl-s" gives two), for showing it.
pub(crate) fn keystrokes_of(key: &str) -> Vec<Keystroke> {
    let os = if cfg!(target_os = "macos") {
        OperatingSystem::Mac
    } else if cfg!(target_os = "windows") {
        OperatingSystem::Windows
    } else {
        OperatingSystem::Linux
    };
    key.split_whitespace().filter_map(|part| Keystroke::parse_with_os(part, os).ok()).collect()
}

pub(crate) fn keybindings_path() -> PathBuf {
    paths::mirai_dir().join("keybindings.json")
}

pub(crate) fn commands() -> Vec<Command> {
    let loaded = LOADED.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    rows()
        .into_iter()
        .map(|row| {
            let id = command_id(&*(row.action)());
            let (key, from_user) = match &*loaded {
                Some(loaded) => {
                    let keys = loaded.keys.get(&id).map(Vec::as_slice).unwrap_or_default();
                    match keys.iter().rev().find(|(_, user)| *user).or_else(|| keys.first()) {
                        Some((key, user)) => (Some(SharedString::from(key.clone())), *user),
                        None => (None, false),
                    }
                }
                None => (row.key.map(SharedString::new_static), false),
            };
            Command { label: row.label, id, key, from_user, editor_only: row.context == EDITOR_CONTEXT, action: row.action }
        })
        .chain(extensions::palette_rows())
        .collect()
}

/// Lines about keybindings.json entries the last load could not use.
pub(crate) fn keybinding_problems() -> Vec<String> {
    LOADED.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).as_ref().map(|loaded| loaded.problems.clone()).unwrap_or_default()
}

/// The GPUI context for a user binding's `when`: editor focus maps to the editor context, no `when` keeps the
/// command's own context, and anything else is not understood yet.
fn context_for_when(when: Option<&str>, own: &'static str, problems: &mut Vec<String>) -> &'static str {
    let Some(when) = when.map(str::trim).filter(|when| !when.is_empty()) else { return own };
    let editor_terms = ["editorTextFocus", "editorFocus", "textInputFocus"];
    if when.split("&&").all(|term| editor_terms.contains(&term.trim())) {
        return EDITOR_CONTEXT;
    }
    problems.push(format!("\"{when}\": this when clause is not supported yet, so the key works wherever the command does"));
    own
}

fn mirai_bindings(cx: &App) -> (Vec<KeyBinding>, Loaded) {
    let rows = rows();
    let ids: Vec<String> = rows.iter().map(|row| command_id(&*(row.action)())).collect();
    let defaults: Vec<DefaultBinding> = rows
        .iter()
        .zip(&ids)
        .map(|(row, id)| DefaultBinding { command: id.clone(), key: row.key.map(str::to_string), when: (row.context == EDITOR_CONTEXT).then(|| EDITOR_WHEN.to_string()) })
        .collect();
    let mut problems = Vec::new();
    let path = keybindings_path();
    let user = match std::fs::read_to_string(&path) {
        Ok(text) => {
            let (user, file_problems) = keymap_core::read_user_file(&text);
            problems.extend(file_problems);
            user
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(error) => {
            problems.push(format!("Couldn't read {}: {error}", path.display()));
            Vec::new()
        }
    };
    let resolved = keymap_core::resolve(&defaults, &user);
    problems.extend(resolved.problems);
    let mut bindings = Vec::new();
    let mut keys: HashMap<String, Vec<(String, bool)>> = HashMap::new();
    for binding in resolved.bindings {
        let Some(index) = ids.iter().position(|id| *id == binding.command) else {
            if extensions::knows(&binding.command) {
                continue;
            }
            problems.push(format!("{}: Mirai has no command with this id", binding.command));
            continue;
        };
        let row = &rows[index];
        let user = binding.source == Source::User;
        let context = if user { context_for_when(binding.when_text.as_deref(), row.context, &mut problems) } else { row.context };
        if user && binding.args.is_some() {
            problems.push(format!("{}: Mirai commands take no args yet, so they are left out", binding.command));
        }
        let predicate = match KeyBindingContextPredicate::parse(context) {
            Ok(predicate) => Some(std::rc::Rc::new(predicate)),
            Err(error) => {
                problems.push(format!("{}: {error}", binding.command));
                continue;
            }
        };
        match KeyBinding::load(&binding.key, (row.action)(), predicate, false, None, cx) {
            Ok(key_binding) => {
                bindings.push(key_binding);
                keys.entry(binding.command.clone()).or_default().push((binding.key.clone(), user));
            }
            Err(error) => problems.push(format!("\"{}\" for {}: {error}", binding.key, binding.command)),
        }
    }
    (bindings, Loaded { keys, problems })
}

pub fn bind_keys(cx: &mut App) {
    mmwm::bind_keys(cx);
    project_panel::bind_keys(cx);
    editor_pane::bind_keys(cx);
    crate::database::register_editor_schema_loader();
    claude_panel::bind_keys(cx);
    crate::diff_view::bind_keys(cx);
    crate::drawer::bind_keys(cx);
    crate::database::bind_keys(cx);
    crate::debugger::toolbar::bind_keys(cx);
    let (bindings, loaded) = mirai_bindings(cx);
    MIRAI_START.store(cx.key_bindings().borrow().bindings().len(), Ordering::SeqCst);
    MIRAI_COUNT.store(bindings.len(), Ordering::SeqCst);
    cx.bind_keys(bindings);
    *LOADED.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(loaded);
    extensions::watch(cx);
}

/// Reads keybindings.json again and swaps Mirai's own bindings for the new ones, leaving every other binding as it
/// was. Returns the problems, if any.
pub(crate) fn reload_keys(cx: &mut App) -> Vec<String> {
    let (bindings, loaded) = mirai_bindings(cx);
    let problems = loaded.problems.clone();
    let keymap = cx.key_bindings();
    let all: Vec<KeyBinding> = keymap.borrow().bindings().cloned().collect();
    let start = MIRAI_START.load(Ordering::SeqCst).min(all.len());
    let end = (start + MIRAI_COUNT.load(Ordering::SeqCst)).min(all.len());
    MIRAI_COUNT.store(bindings.len(), Ordering::SeqCst);
    let mut next = Vec::with_capacity(all.len() - (end - start) + bindings.len());
    next.extend(all[..start].iter().cloned());
    next.extend(bindings);
    next.extend(all[end..].iter().cloned());
    cx.clear_key_bindings();
    cx.bind_keys(next);
    *LOADED.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(loaded);
    extensions::install_keys(cx);
    problems
}

impl MiraiWindow {
    pub(crate) fn on_new_thread(&mut self, _: &NewThread, _: &mut Window, cx: &mut Context<Self>) {
        self.new_thread(None, cx);
    }

    pub(crate) fn on_open_settings(&mut self, _: &OpenSettings, _: &mut Window, cx: &mut Context<Self>) {
        let tab = self.settings_modal.open.unwrap_or(SettingsTab::Look);
        self.open_settings(tab, cx);
    }

    pub(crate) fn on_open_database(&mut self, _: &OpenDatabase, _: &mut Window, cx: &mut Context<Self>) {
        self.open_database(cx);
    }

    pub(crate) fn on_open_todo(&mut self, _: &OpenTodo, _: &mut Window, cx: &mut Context<Self>) {
        self.open_todo(cx);
    }

    pub(crate) fn on_open_brain(&mut self, _: &OpenBrain, _: &mut Window, cx: &mut Context<Self>) {
        self.open_brain(cx);
    }

    /// The Brain tab; it reads the brain again as it opens.
    pub(crate) fn open_brain(&mut self, cx: &mut Context<Self>) {
        self.page = crate::Page::Brain;
        self.brain_view.update(cx, |brain, cx| brain.refresh(cx));
        cx.notify();
    }

    pub(crate) fn on_open_extensions(&mut self, _: &OpenExtensions, window: &mut Window, cx: &mut Context<Self>) {
        self.open_extensions(window, cx);
    }

    pub(crate) fn on_queue_prompt(&mut self, _: &QueuePrompt, window: &mut Window, cx: &mut Context<Self>) {
        self.send_message(window, cx);
    }

    pub(crate) fn on_open_usage(&mut self, _: &OpenUsage, _: &mut Window, cx: &mut Context<Self>) {
        self.open_usage(cx);
    }

    pub(crate) fn on_open_accounts(&mut self, _: &OpenAccounts, _: &mut Window, cx: &mut Context<Self>) {
        self.open_accounts(cx);
    }

    pub(crate) fn on_show_thread(&mut self, _: &ShowThread, _: &mut Window, cx: &mut Context<Self>) {
        self.show_chat(cx);
    }

    pub(crate) fn on_focus_search(&mut self, _: &FocusSearch, window: &mut Window, cx: &mut Context<Self>) {
        self.search.update(cx, |search, cx| search.focus(window, cx));
    }

    pub(crate) fn on_focus_composer(&mut self, _: &FocusComposer, window: &mut Window, cx: &mut Context<Self>) {
        self.show_chat(cx);
        self.composer.update(cx, |composer, cx| composer.focus(window, cx));
        cx.notify();
    }

    /// Ctrl+J: the bottom terminal panel, like VS Code.
    pub(crate) fn on_toggle_claude_panel(&mut self, _: &ToggleClaudePanel, _: &mut Window, cx: &mut Context<Self>) {
        self.toggle_bottom_panel(cx);
    }

    pub(crate) fn on_show_source_control(&mut self, _: &ShowSourceControl, _: &mut Window, cx: &mut Context<Self>) {
        self.show_side_view(crate::layout_regions::SideView::Git, cx);
    }

    pub(crate) fn on_toggle_sidebar(&mut self, _: &ToggleSidebar, _: &mut Window, cx: &mut Context<Self>) {
        self.toggle_sidebar(cx);
    }

    pub(crate) fn on_go_to_definition_at_cursor(&mut self, _: &GoToDefinitionAtCursor, window: &mut Window, cx: &mut Context<Self>) {
        if self.showing_file(cx) {
            self.editor_pane.update(cx, |pane, cx| pane.go_to_definition(window, cx));
        }
    }

    pub(crate) fn on_find_all_references(&mut self, _: &editor_pane::FindAllReferences, window: &mut Window, cx: &mut Context<Self>) {
        self.editor_pane.update(cx, |pane, cx| pane.find_references(window, cx));
    }

    pub(crate) fn on_show_callers(&mut self, _: &editor_pane::ShowCallers, window: &mut Window, cx: &mut Context<Self>) {
        if self.showing_file(cx) {
            self.editor_pane.update(cx, |pane, cx| pane.show_callers(window, cx));
        }
    }

    pub(crate) fn on_show_type_hierarchy(&mut self, _: &editor_pane::ShowTypeHierarchy, window: &mut Window, cx: &mut Context<Self>) {
        if self.showing_file(cx) {
            self.editor_pane.update(cx, |pane, cx| pane.show_type_hierarchy(window, cx));
        }
    }

    pub(crate) fn on_find_references(&mut self, _: &FindReferences, window: &mut Window, cx: &mut Context<Self>) {
        if self.showing_file(cx) {
            self.editor_pane.update(cx, |pane, cx| pane.find_references(window, cx));
        }
    }

    pub(crate) fn on_rename_symbol(&mut self, _: &RenameSymbol, window: &mut Window, cx: &mut Context<Self>) {
        if self.showing_file(cx) {
            self.editor_pane.update(cx, |pane, cx| pane.start_rename(window, cx));
        }
    }

    pub(crate) fn on_quick_fix(&mut self, _: &QuickFix, window: &mut Window, cx: &mut Context<Self>) {
        if self.showing_file(cx) {
            self.editor_pane.update(cx, |pane, cx| pane.show_quick_fixes(window, cx));
        }
    }

    pub(crate) fn on_format_document(&mut self, _: &FormatDocument, window: &mut Window, cx: &mut Context<Self>) {
        if self.showing_file(cx) {
            self.editor_pane.update(cx, |pane, cx| pane.format_document(window, cx));
        }
    }

    pub(crate) fn on_toggle_theme(&mut self, _: &ToggleTheme, _: &mut Window, cx: &mut Context<Self>) {
        let dark = !self.hub.read().dark_theme;
        self.hub.send(hub::HubCall::SetTheme { dark });
        theme::set_dark(dark, cx);
    }

    pub(crate) fn on_reload_keybindings(&mut self, _: &ReloadKeybindings, window: &mut Window, cx: &mut Context<Self>) {
        let problems = reload_keys(cx);
        let message = match problems.len() {
            0 => "Keyboard shortcuts reloaded".to_string(),
            1 => format!("Keyboard shortcuts reloaded. One entry was skipped: {}", problems[0]),
            count => format!("Keyboard shortcuts reloaded. {count} entries were skipped; see Settings, Keyboard shortcuts"),
        };
        window.push_notification(message, cx);
        cx.notify();
    }

    pub(crate) fn on_open_keybindings_file(&mut self, _: &OpenKeybindingsFile, window: &mut Window, cx: &mut Context<Self>) {
        let path = keybindings_path();
        if !path.exists() {
            if let Some(folder) = path.parent() {
                let _ = std::fs::create_dir_all(folder);
            }
            let starter = "// Mirai keyboard shortcuts, in VS Code's keybindings.json format.\n// Run \"Reload keyboard shortcuts\" after saving. Put \"-\" before a command to remove its default key.\n// Example: { \"key\": \"ctrl+shift+k\", \"command\": \"mirai.toggleProblems\" }\n[\n]\n";
            if let Err(error) = std::fs::write(&path, starter) {
                window.push_notification(format!("Couldn't create {}: {error}", path.display()), cx);
                return;
            }
        }
        self.open_file(path, window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn ids_follow_the_action_names() {
        assert_eq!(command_id(&SaveFile), "mirai.saveFile");
        assert_eq!(command_id(&editor_pane::InlineAiEdit), "mirai.inlineAiEdit");
    }

    #[::core::prelude::v1::test]
    fn every_vscode_alias_names_a_mirai_command() {
        let ids: Vec<String> = rows().iter().map(|row| command_id(&*(row.action)())).collect();
        for (vscode, mirai) in keymap_core::aliases::all() {
            assert!(ids.iter().any(|id| id == mirai), "{vscode} maps to {mirai}, which no row has");
        }
    }

    /// A default shortcut as the check compares it: its chords, where it works and what it runs.
    type Shortcut = (Vec<(Modifiers, String)>, String, String);

    fn chords(keystrokes: impl IntoIterator<Item = Keystroke>) -> Vec<(Modifiers, String)> {
        keystrokes.into_iter().map(|keystroke| (keystroke.modifiers, keystroke.key)).collect()
    }

    /// Every default shortcut: Mirai's command table plus the panels' own lists.
    fn all_default_shortcuts() -> Vec<Shortcut> {
        let mut shortcuts: Vec<Shortcut> = rows()
            .into_iter()
            .filter_map(|row| {
                let key = row.key?;
                let keystrokes = key.split_whitespace().map(|part| Keystroke::parse(part).unwrap_or_else(|error| panic!("{} has a bad key {key}: {error}", row.label)));
                let context = KeyBindingContextPredicate::parse(row.context).expect("context parses").to_string();
                Some((chords(keystrokes), context, (row.action)().name().to_string()))
            })
            .collect();
        let panel_lists = [
            editor_pane::default_bindings(),
            project_panel::default_bindings(),
            claude_panel::default_bindings(),
            crate::diff_view::default_bindings(),
            crate::drawer::default_bindings(),
            crate::database::default_bindings(),
        ];
        for binding in panel_lists.into_iter().flatten() {
            let keystrokes = binding.keystrokes().iter().map(|keystroke| keystroke.inner().clone());
            let context = binding.predicate().map(|predicate| predicate.to_string()).unwrap_or_default();
            shortcuts.push((chords(keystrokes), context, binding.action().name().to_string()));
        }
        shortcuts
    }

    /// Two actions on the same keys in the same place means one of them never runs.
    #[::core::prelude::v1::test]
    fn no_two_default_shortcuts_clash() {
        let shortcuts = all_default_shortcuts();
        let mut clashes = Vec::new();
        for (index, (keys, context, action)) in shortcuts.iter().enumerate() {
            for (other_keys, other_context, other_action) in &shortcuts[index + 1..] {
                if keys == other_keys && context == other_context && action != other_action {
                    clashes.push(format!("{keys:?} in \"{context}\": {action} and {other_action}"));
                }
            }
        }
        assert!(clashes.is_empty(), "shortcuts that clash:\n{}", clashes.join("\n"));
    }

    #[::core::prelude::v1::test]
    fn the_clash_check_sees_every_list() {
        let shortcuts = all_default_shortcuts();
        for action in ["mirai::SaveFile", "editor_pane::AddNextOccurrence", "project_panel::RenameSelected", "claude_panel::NewTerminalTab", "drawer::CloseDrawer"] {
            assert!(shortcuts.iter().any(|(_, _, name)| name == action), "{action} is missing from the check");
        }
    }

    #[::core::prelude::v1::test]
    fn editor_when_maps_to_the_editor_context() {
        let mut problems = Vec::new();
        assert_eq!(context_for_when(Some("editorTextFocus && textInputFocus"), KEY_CONTEXT, &mut problems), EDITOR_CONTEXT);
        assert_eq!(context_for_when(None, EDITOR_CONTEXT, &mut problems), EDITOR_CONTEXT);
        assert!(problems.is_empty());
        assert_eq!(context_for_when(Some("resourceExtname == .rs"), KEY_CONTEXT, &mut problems), KEY_CONTEXT);
        assert_eq!(problems.len(), 1);
    }
}
