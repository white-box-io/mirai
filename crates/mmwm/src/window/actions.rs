//! mmwm's keys. They work only in the mmwm window: Ctrl+N new thread, Ctrl+K quick switch, Ctrl+Q add the draft to
//! the queue, Ctrl+R review, Ctrl+B sidebar, Ctrl+Alt+B right panel, Alt+Left / Alt+Right back and forward,
//! Ctrl+1..9 tabs, Ctrl+W close the tab. Plain keys (1–9, Esc, arrows) act on the page when no text box is typed in.

use gpui_kit::*;

use super::MmwmWindow;
use super::nav::Page;
use crate::kit::{Sound, play};

actions!(mmwm, [NewChat, QuickSwitch, AddToQueue, ShowNeedsYou, ShowReview, ToggleSidebar, ToggleRightPanel, GoBack, GoForward, CloseTab, Tab1, Tab2, Tab3, Tab4, Tab5, Tab6, Tab7, Tab8, Tab9]);

pub const KEY_CONTEXT: &str = "Mmwm";

pub fn bind_keys(cx: &mut App) {
    let context = Some(KEY_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("ctrl-n", NewChat, context),
        KeyBinding::new("ctrl-k", QuickSwitch, context),
        KeyBinding::new("ctrl-q", AddToQueue, context),
        KeyBinding::new("ctrl-r", ShowReview, context),
        KeyBinding::new("ctrl-b", ToggleSidebar, context),
        KeyBinding::new("ctrl-alt-b", ToggleRightPanel, context),
        KeyBinding::new("alt-left", GoBack, context),
        KeyBinding::new("alt-right", GoForward, context),
        KeyBinding::new("ctrl-w", CloseTab, context),
        KeyBinding::new("ctrl-1", Tab1, context),
        KeyBinding::new("ctrl-2", Tab2, context),
        KeyBinding::new("ctrl-3", Tab3, context),
        KeyBinding::new("ctrl-4", Tab4, context),
        KeyBinding::new("ctrl-5", Tab5, context),
        KeyBinding::new("ctrl-6", Tab6, context),
        KeyBinding::new("ctrl-7", Tab7, context),
        KeyBinding::new("ctrl-8", Tab8, context),
        KeyBinding::new("ctrl-9", Tab9, context),
    ]);
}

/// Registers every action on the window's root.
pub(super) fn on_actions(root: Stateful<Div>, cx: &mut Context<MmwmWindow>) -> Stateful<Div> {
    on_tab_actions(root, cx)
        .on_action(cx.listener(|this, _: &NewChat, window, cx| this.start_new_thread(None, window, cx)))
        .on_action(cx.listener(|this, _: &QuickSwitch, window, cx| this.toggle_quick_switch(window, cx)))
        .on_action(cx.listener(|this, _: &AddToQueue, window, cx| {
            let folder = this.current_folder();
            this.add_draft_to_queue(folder, window, cx);
        }))
        .on_action(cx.listener(|this, _: &ShowNeedsYou, window, cx| this.go_to(Page::NeedsYou, window, cx)))
        .on_action(cx.listener(|this, _: &ShowReview, window, cx| this.toggle_review(window, cx)))
        .on_action(cx.listener(|this, _: &ToggleSidebar, _, cx| this.toggle_sidebar(cx)))
        .on_action(cx.listener(|this, _: &ToggleRightPanel, _, cx| this.toggle_right_panel(cx)))
        .on_action(cx.listener(|this, _: &GoBack, window, cx| this.go_back(window, cx)))
        .on_action(cx.listener(|this, _: &GoForward, window, cx| this.go_forward(window, cx)))
}

fn on_tab_actions(root: Stateful<Div>, cx: &mut Context<MmwmWindow>) -> Stateful<Div> {
    root.on_action(cx.listener(|this, _: &CloseTab, window, cx| {
        if let Some(thread_id) = this.page().thread_id().map(String::from) {
            this.close_tab(thread_id, window, cx);
        }
    }))
    .on_action(cx.listener(|this, _: &Tab1, window, cx| this.select_tab(1, window, cx)))
    .on_action(cx.listener(|this, _: &Tab2, window, cx| this.select_tab(2, window, cx)))
    .on_action(cx.listener(|this, _: &Tab3, window, cx| this.select_tab(3, window, cx)))
    .on_action(cx.listener(|this, _: &Tab4, window, cx| this.select_tab(4, window, cx)))
    .on_action(cx.listener(|this, _: &Tab5, window, cx| this.select_tab(5, window, cx)))
    .on_action(cx.listener(|this, _: &Tab6, window, cx| this.select_tab(6, window, cx)))
    .on_action(cx.listener(|this, _: &Tab7, window, cx| this.select_tab(7, window, cx)))
    .on_action(cx.listener(|this, _: &Tab8, window, cx| this.select_tab(8, window, cx)))
    .on_action(cx.listener(|this, _: &Tab9, window, cx| this.select_tab(9, window, cx)))
}

/// 0 for "1", 1 for "2"...
fn answer_index(key: &str) -> Option<usize> {
    let number: usize = key.parse().ok()?;
    (1..=9).contains(&number).then(|| number - 1)
}

impl MmwmWindow {
    pub(crate) fn start_new_thread(&mut self, folder: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        play(Sound::NewThread);
        self.new_chat(folder, window, cx);
    }

    /// Ctrl+R: the shown thread's changes, and back to its chat.
    pub(crate) fn toggle_review(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let page = match self.page().clone() {
            Page::Thread(thread_id) | Page::PullRequest(thread_id) => Page::Review(thread_id),
            Page::Review(thread_id) => Page::Thread(thread_id),
            _ => return,
        };
        play(Sound::Select);
        self.go_to(page, window, cx);
    }

    /// Keys while no text box has the focus.
    pub(super) fn on_plain_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let modifiers = event.keystroke.modifiers;
        if modifiers.control || modifiers.alt || modifiers.platform {
            return;
        }
        let key = event.keystroke.key.as_str();
        if key == "escape" && self.on_escape(window, cx) {
            cx.stop_propagation();
            return;
        }
        if !self.focus_handle.is_focused(window) {
            return;
        }
        let used = match (self.page().clone(), answer_index(key)) {
            (Page::NeedsYou, Some(index)) => self.answer_picked(index, cx),
            (Page::NeedsYou, None) => self.move_picked_need(key, window, cx),
            (Page::Thread(thread_id), Some(index)) => self.answer_question(&thread_id, index, cx),
            _ => false,
        };
        if used {
            cx.stop_propagation();
        }
    }

    /// Esc closes what lies on top, then leaves a page that belongs to a thread.
    fn on_escape(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.restore.take().is_some() || std::mem::take(&mut self.access_menu.open) {
            play(Sound::PanelClose);
            cx.notify();
            return true;
        }
        match self.page().clone() {
            Page::Review(_) if self.review.noting.take().is_some() => cx.notify(),
            Page::Review(thread_id) | Page::PullRequest(thread_id) => self.open_thread(thread_id, window, cx),
            _ => return false,
        }
        true
    }
}
