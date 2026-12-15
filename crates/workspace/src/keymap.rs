//! Keyboard shortcuts and the list of commands the command palette shows.

use gpui_kit::*;

use crate::{MiraiWindow, SettingsTab};

actions!(
    mirai,
    [NewThread, OpenSettings, OpenAccounts, OpenUsage, OpenDatabase, OpenTodo, OpenExtensions, QueuePrompt, ImprovePrompt, OpenCommandPalette, ShowShortcuts, FocusSearch, FocusComposer, ToggleClaudePanel, ToggleChatPanel, ShowSourceControl, ToggleTheme, ShowThread, ToggleProjectPanel, ToggleSidebar, SaveFile, CloseFile, ReopenClosedTab, OpenFileFinder, FocusProjectSearch, ProjectReplace, GoToSymbol, ToggleOutline, GoToLine, ToggleProblems, OpenRecentProjects, GoToDefinitionAtCursor, FindReferences, RenameSymbol, QuickFix, FormatDocument, CycleRecentFile, PreviousThreadTab, ToggleSplit, SplitDown, OpenServerTerminal, DeployChanges, RecordWindow, StopWindowRecording]
);

pub const KEY_CONTEXT: &str = "Mirai";

/// Keys a terminal program also uses (Ctrl+G, F2, F12) only work while an editor has focus.
const EDITOR_CONTEXT: &str = "Input && mode == editor";

/// One palette row: its label, its shortcut (gpui key text) and how to make its action.
pub(crate) struct Command {
    pub label: &'static str,
    pub key: Option<&'static str>,
    /// Works only in an open file; the palette hides it when none is shown.
    pub editor_only: bool,
    pub action: fn() -> Box<dyn Action>,
}

/// One list feeds both the palette and the key bindings, so the shortcut a row shows is the one that works.
macro_rules! commands {
    ($(($label:expr, $key:expr, $context:expr, $action:expr)),* $(,)?) => {
        pub(crate) fn commands() -> Vec<Command> {
            vec![$(Command { label: $label, key: $key, editor_only: $context == EDITOR_CONTEXT, action: || Box::new($action) }),*]
        }

        fn key_bindings() -> Vec<KeyBinding> {
            let mut bindings = Vec::new();
            $(if let Some(key) = $key {
                bindings.push(KeyBinding::new(key, $action, Some($context)));
            })*
            bindings
        }
    };
}

commands!(
    ("New thread", Some("ctrl-n"), KEY_CONTEXT, NewThread),
    ("Go to file", Some("ctrl-p"), KEY_CONTEXT, OpenFileFinder),
    ("Switch to recent file", Some("ctrl-tab"), KEY_CONTEXT, CycleRecentFile),
    ("Previous thread tab", Some("ctrl-shift-tab"), KEY_CONTEXT, PreviousThreadTab),
    ("Split editor right / close split", None, EDITOR_CONTEXT, ToggleSplit),
    ("Split editor down", None, EDITOR_CONTEXT, SplitDown),
    ("Go to line", Some("ctrl-g"), EDITOR_CONTEXT, GoToLine),
    ("Open recent project", Some("ctrl-alt-r"), KEY_CONTEXT, OpenRecentProjects),
    ("Go to definition", Some("f12"), EDITOR_CONTEXT, GoToDefinitionAtCursor),
    ("Find references", Some("shift-f12"), EDITOR_CONTEXT, FindReferences),
    ("Rename symbol", Some("f2"), EDITOR_CONTEXT, RenameSymbol),
    ("Quick fix", Some("ctrl-."), EDITOR_CONTEXT, QuickFix),
    ("Format document", Some("shift-alt-f"), EDITOR_CONTEXT, FormatDocument),
    ("Ask AI about selection", None, EDITOR_CONTEXT, editor_pane::AskAiAboutSelection),
    ("Edit selection with AI", None, EDITOR_CONTEXT, editor_pane::InlineAiEdit),
    ("Search in project", Some("ctrl-shift-f"), KEY_CONTEXT, FocusProjectSearch),
    ("Replace in project", Some("ctrl-shift-h"), KEY_CONTEXT, ProjectReplace),
    ("Go to symbol in file", Some("ctrl-shift-o"), EDITOR_CONTEXT, GoToSymbol),
    ("Toggle outline", None, EDITOR_CONTEXT, ToggleOutline),
    ("Focus message box", Some("ctrl-l"), KEY_CONTEXT, FocusComposer),
    ("Show the open thread", None, KEY_CONTEXT, ShowThread),
    ("Accounts, quotas and limits", Some("ctrl-shift-a"), KEY_CONTEXT, OpenAccounts),
    ("Usage: tokens and cost", Some("ctrl-shift-u"), KEY_CONTEXT, OpenUsage),
    ("Database: query, compare, pull, activity", Some("ctrl-shift-d"), KEY_CONTEXT, OpenDatabase),
    ("Todo and notes", Some("ctrl-alt-t"), KEY_CONTEXT, OpenTodo),
    ("Extensions", Some("ctrl-shift-x"), KEY_CONTEXT, OpenExtensions),
    ("Add message to queue", Some("alt-enter"), KEY_CONTEXT, QueuePrompt),
    ("Improve prompt", Some("ctrl-shift-i"), KEY_CONTEXT, ImprovePrompt),
    ("Open server terminal", None, KEY_CONTEXT, OpenServerTerminal),
    ("Deploy changes…", None, KEY_CONTEXT, DeployChanges),
    ("Record window", None, KEY_CONTEXT, RecordWindow),
    ("Stop recording", None, KEY_CONTEXT, StopWindowRecording),
    ("Toggle problems panel", Some("ctrl-shift-m"), KEY_CONTEXT, ToggleProblems),
    ("Toggle panel (terminal, problems)", Some("ctrl-j"), KEY_CONTEXT, ToggleClaudePanel),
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
);

pub fn bind_keys(cx: &mut App) {
    project_panel::bind_keys(cx);
    editor_pane::bind_keys(cx);
    claude_panel::bind_keys(cx);
    crate::diff_view::bind_keys(cx);
    crate::drawer::bind_keys(cx);
    crate::database::bind_keys(cx);
    cx.bind_keys(key_bindings());
}

impl MiraiWindow {
    pub(crate) fn on_new_thread(&mut self, _: &NewThread, _: &mut Window, cx: &mut Context<Self>) {
        self.new_thread(None, cx);
    }

    pub(crate) fn on_open_settings(&mut self, _: &OpenSettings, _: &mut Window, cx: &mut Context<Self>) {
        self.open_settings(SettingsTab::Look, cx);
    }

    pub(crate) fn on_open_database(&mut self, _: &OpenDatabase, _: &mut Window, cx: &mut Context<Self>) {
        self.open_database(cx);
    }

    pub(crate) fn on_open_todo(&mut self, _: &OpenTodo, _: &mut Window, cx: &mut Context<Self>) {
        self.open_todo(cx);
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

    /// Ctrl+J: the bottom panel (terminals and Problems), like VS Code.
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
}
