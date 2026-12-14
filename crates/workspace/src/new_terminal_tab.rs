//! The "New terminal" thread tab: a placeholder tab that shows the agent launcher until a terminal starts.
//! Its id has no `tt:` prefix, so it is never looked up as a stored thread, and it is never saved.

use gpui_kit::component::{ActiveTheme as _, v_flex};
use gpui_kit::*;

use crate::MiraiWindow;

pub(crate) const NEW_TERMINAL_TAB: &str = "tt-new";

pub(crate) fn is_new_terminal_tab(thread_id: &str) -> bool {
    thread_id == NEW_TERMINAL_TAB
}

impl MiraiWindow {
    pub(crate) fn open_new_terminal_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_thread(NEW_TERMINAL_TAB.to_string(), cx);
        self.claude_panel.update(cx, |panel, cx| panel.open_launcher_on_page(window, cx));
    }

    pub(crate) fn new_terminal_tab_is_open(&self) -> bool {
        self.thread_tabs.iter().any(|id| is_new_terminal_tab(id))
    }

    pub(crate) fn new_terminal_page_selected(&self) -> bool {
        self.selected_thread.as_deref().is_some_and(is_new_terminal_tab)
    }

    pub(crate) fn render_new_terminal_page(&mut self, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme().clone();
        let launcher = self.claude_panel.update(cx, |panel, cx| panel.render_page_launcher(cx));
        v_flex().size_full().bg(theme.background).child(self.render_terminal_header(cx)).child(div().flex_1().min_h_0().w_full().child(launcher))
    }
}
