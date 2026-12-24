//! The page of a terminal thread: the CLI's live terminal under the thread tabs.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use claude_panel::terminal_threads::TerminalThread;
use gpui_kit::component::button::Button;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::*;

use crate::{MiraiWindow, muted_row};

#[derive(Default)]
pub(crate) struct TerminalThreadPage {
    /// Threads whose terminal was already asked to open once; a later miss means it was closed.
    open_requested: HashSet<String>,
    /// The thread the page showed at the last frame; a change redraws the dock.
    last_page_thread: Option<String>,
    /// The CLI's own log file per stored thread id, for the threads where one was found.
    pub(crate) log_files: HashMap<String, PathBuf>,
}

impl MiraiWindow {
    pub(crate) fn render_terminal_thread_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme().clone();
        let tab_id = self.selected_thread.clone().unwrap_or_default();
        let Some(thread) = self.terminal_threads.find(&tab_id).cloned() else {
            return v_flex().size_full().bg(theme.background).child(self.render_terminal_header(cx)).child(muted_row("This thread is no longer stored.", cx).py_2());
        };
        self.claude_panel.read(cx).page_thread.replace(Some(thread.id.clone()));
        let just_requested = self.ensure_terminal_started(&tab_id, &thread, window, cx);
        v_flex().size_full().bg(theme.background).child(self.render_terminal_header(cx)).child(self.render_live_terminal(&thread, just_requested, cx))
    }

    /// Redraws the dock when the thread shown as a page changed since the last frame.
    pub(crate) fn sync_page_thread(&mut self, cx: &mut Context<Self>) {
        let shown = self.claude_panel.read(cx).page_thread.borrow().clone();
        if shown == self.terminal_page.last_page_thread {
            return;
        }
        self.terminal_page.last_page_thread = shown;
        self.claude_panel.update(cx, |panel, cx| {
            panel.sync_dock_tabs();
            cx.notify();
        });
    }

    pub(crate) fn resume_terminal_thread(&mut self, raw_thread_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.claude_panel.update(cx, |panel, cx| panel.open_terminal_thread(raw_thread_id, window, cx));
        cx.notify();
    }

    /// Opens or resumes the thread's terminal the first time its page shows. True when it was just asked to open.
    fn ensure_terminal_started(&mut self, tab_id: &str, thread: &TerminalThread, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let running = self.claude_panel.read(cx).thread_is_running(&thread.id);
        if running || !self.terminal_page.open_requested.insert(tab_id.to_string()) {
            return false;
        }
        let view = cx.entity();
        let thread_id = thread.id.clone();
        window.defer(cx, move |window, cx| {
            view.update(cx, |this, cx| this.resume_terminal_thread(&thread_id, window, cx));
        });
        true
    }

    pub(crate) fn render_terminal_header(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        h_flex()
            .h(px(32.))
            .flex_none()
            .pr_1()
            .gap_1()
            .items_center()
            .text_size(ui::kit::scale::TypeStyle::Body.size(cx))
            .border_b_1()
            .border_color(ui::synara::inset_border(cx))
            .bg(theme.tab_bar)
            .child(self.render_thread_tabs(cx))
            .child(self.render_new_thread_button(cx))
    }

    fn render_live_terminal(&self, thread: &TerminalThread, just_requested: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = self.claude_panel.read(cx).terminal_view_for_thread(&thread.id);
        let raw_id = thread.id.clone();
        match view {
            Some(view) => div().flex_1().min_h_0().w_full().child(view).into_any_element(),
            None if just_requested => v_flex().flex_1().items_center().justify_center().child(muted_row("Starting…", cx)).into_any_element(),
            None => v_flex()
                .flex_1()
                .items_center()
                .justify_center()
                .gap_2()
                .child(muted_row("Terminal is not running", cx))
                .child(Button::new("terminal-thread-start").outline().label("Resume").on_click(cx.listener(move |this, _, window, cx| this.resume_terminal_thread(&raw_id, window, cx))))
                .into_any_element(),
        }
    }
}
