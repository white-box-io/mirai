//! Terminals VS Code extensions open: each is a tab of its own in the bottom panel, found again by the host's id
//! to type text into it, show it or close it.

use ext_host_ui::ExtHostEvent;
use gpui_kit::*;

use crate::MiraiWindow;
use crate::dock_tabs::DockPane;

impl MiraiWindow {
    /// Handles the terminal events; false for any other event.
    pub(crate) fn on_ext_terminal_event(&mut self, event: &ExtHostEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        match event {
            ExtHostEvent::CreateTerminal { id, name, cwd, shell, args, env } => {
                self.add_dock_pane(DockPane::Terminal, cx);
                let Some(dock_id) = self.dock.tabs.iter().rev().find(|tab| tab.pane == DockPane::Terminal).map(|tab| tab.id) else { return true };
                // Tabs are found by title, so two terminals with one name get a number.
                let taken = self.ext_terminals.values().filter(|(_, title)| title == name || title.starts_with(&format!("{name} ("))).count();
                let title = if taken == 0 { name.clone() } else { format!("{name} ({})", taken + 1) };
                self.ext_terminals.insert(id.clone(), (dock_id, title.clone()));
                let (shell, args, cwd, env) = (shell.clone(), args.clone(), cwd.clone(), env.clone());
                self.terminal_panel(dock_id).update(cx, |panel, cx| panel.open_extension_terminal(title, shell, args, cwd, env, window, cx));
                self.show_bottom_terminal(dock_id, cx);
            }
            ExtHostEvent::TerminalSendText { id, text, execute } => {
                let Some((dock_id, title)) = self.ext_terminals.get(id).cloned() else { return true };
                // The shell may still be starting; text typed now waits in its input.
                self.terminal_panel(dock_id).update(cx, |panel, cx| panel.send_text_to_terminal(&title, text, *execute, cx));
            }
            ExtHostEvent::TerminalShow(id) => {
                let Some((dock_id, title)) = self.ext_terminals.get(id).cloned() else { return true };
                self.show_bottom_terminal(dock_id, cx);
                self.terminal_panel(dock_id).update(cx, |panel, cx| panel.select_terminal_titled(&title, window, cx));
            }
            ExtHostEvent::TerminalDispose(id) => {
                let Some((dock_id, title)) = self.ext_terminals.remove(id) else { return true };
                self.terminal_panel(dock_id).update(cx, |panel, cx| panel.close_terminal_titled(&title, window, cx));
            }
            _ => return false,
        }
        cx.notify();
        true
    }
}
