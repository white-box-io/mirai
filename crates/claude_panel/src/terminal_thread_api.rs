//! What the sidebar and the thread page call to reach a terminal thread's tab.

use gpui_kit::*;

use crate::ClaudePanel;
use crate::terminal_tabs::tab_from_thread;

impl ClaudePanel {
    fn tab_index_for_thread(&self, thread_id: &str) -> Option<usize> {
        self.terminal_tabs.iter().position(|tab| tab.thread_id.as_deref() == Some(thread_id))
    }

    pub fn terminal_view_for_thread(&self, thread_id: &str) -> Option<Entity<terminal::TerminalView>> {
        let index = self.tab_index_for_thread(thread_id)?;
        self.terminal_tabs[index].view.clone()
    }

    pub fn thread_is_running(&self, thread_id: &str) -> bool {
        self.terminal_view_for_thread(thread_id).is_some()
    }

    /// Selects the thread's open tab, or opens a new tab that resumes the stored conversation.
    pub fn open_terminal_thread(&mut self, thread_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(index) = self.tab_index_for_thread(thread_id) {
            self.select_terminal_tab(index, window, cx);
            return;
        }
        let Some(thread) = self.terminal_store.get(thread_id) else { return };
        self.terminal_counter += 1;
        let Some(tab) = tab_from_thread(&thread, self.terminal_counter) else {
            self.terminal_counter -= 1;
            return;
        };
        self.push_and_start_tab(tab, window, cx);
    }

    /// Shows the terminal launcher (project, CLI, account) with the current project preselected.
    pub fn open_launcher(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.tab = crate::LeaderTab::Terminal;
        self.show_launcher(window, cx);
    }

    /// Shows the launcher in the thread page instead of the dock; it offers agent CLIs only.
    pub fn open_launcher_on_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_launcher(window, cx);
        self.launcher_on_page = true;
    }

    pub fn render_page_launcher(&mut self, cx: &mut Context<Self>) -> AnyElement {
        self.render_launcher(cx)
    }

    pub fn close_page_launcher(&mut self, cx: &mut Context<Self>) {
        if self.launcher_on_page {
            self.launcher = None;
            self.launcher_on_page = false;
            cx.notify();
        }
    }
}
