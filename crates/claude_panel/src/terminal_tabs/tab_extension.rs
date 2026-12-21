//! Terminals that VS Code extensions open (`window.createTerminal`): a tab with the extension's shell, folder
//! and environment, found again by its title to type text into (`terminal.sendText`) or close it.

use std::path::PathBuf;

use super::*;
use crate::LeaderTab;

impl ClaudePanel {
    /// Opens a terminal tab titled `title` running `shell args` (the default shell when `shell` is none) in
    /// `cwd` (the panel's folder when none), with `env` added to the usual environment.
    pub fn open_extension_terminal(&mut self, title: String, shell: Option<String>, args: Vec<String>, cwd: Option<PathBuf>, env: Vec<(String, String)>, window: &mut Window, cx: &mut Context<Self>) {
        let folder = cwd.as_ref().map(|path| path.display().to_string()).unwrap_or_else(|| self.shell_folder());
        let command = match shell {
            Some(program) => Some(terminal::TerminalCommand { program, args, cwd: crate::shell_picker::terminal_cwd(&folder), env: crate::shell_picker::terminal_env() }),
            None => self.default_shell_command(&folder),
        };
        let Some(mut command) = command else {
            self.terminal_error = Some("No shell found on this computer.".to_string());
            cx.notify();
            return;
        };
        command.env.extend(env);
        self.tab = LeaderTab::Terminal;
        self.open_terminal_command_tab(title, command, window, cx);
    }

    /// Types `text` into the tab titled `title`; false when there is no such tab.
    pub fn send_text_to_terminal(&mut self, title: &str, text: &str, execute: bool, cx: &mut Context<Self>) -> bool {
        let Some(view) = self.terminal_tabs.iter().find(|tab| tab.custom.as_ref().is_some_and(|custom| custom.title == title)).and_then(|tab| tab.view.clone()) else { return false };
        view.update(cx, |view, cx| {
            view.send_text(text, execute);
            cx.notify();
        });
        true
    }

    /// Shows the tab titled `title`.
    pub fn select_terminal_titled(&mut self, title: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(index) = self.terminal_tabs.iter().position(|tab| tab.custom.as_ref().is_some_and(|custom| custom.title == title)) else { return false };
        self.tab = LeaderTab::Terminal;
        self.select_terminal_tab(index, window, cx);
        true
    }

    /// Closes the tab titled `title`.
    pub fn close_terminal_titled(&mut self, title: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(index) = self.terminal_tabs.iter().position(|tab| tab.custom.as_ref().is_some_and(|custom| custom.title == title)) {
            self.close_terminal_tab(index, window, cx);
        }
    }
}
