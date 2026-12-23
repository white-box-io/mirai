//! mmwm's keys: Ctrl+N new chat, Ctrl+K quick switch, Ctrl+Q add the draft to the queue, Ctrl+B side bar,
//! Ctrl+Alt+B right panel, Alt+Left / Alt+Right back and forward, Ctrl+1..9 tabs, Ctrl+W close the tab.
//! They work only in the mmwm window.

use gpui_kit::*;

use super::MmwmWindow;
use super::nav::Page;

actions!(mmwm, [NewChat, QuickSwitch, AddToQueue, ShowNeedsYou, ToggleSidebar, ToggleRightPanel, GoBack, GoForward, CloseTab, Tab1, Tab2, Tab3, Tab4, Tab5, Tab6, Tab7, Tab8, Tab9]);

pub const KEY_CONTEXT: &str = "Mmwm";

pub fn bind_keys(cx: &mut App) {
    let context = Some(KEY_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("ctrl-n", NewChat, context),
        KeyBinding::new("ctrl-k", QuickSwitch, context),
        KeyBinding::new("ctrl-q", AddToQueue, context),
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

/// Registers the tab keys on the window's root.
pub(super) fn on_tab_actions(root: Stateful<Div>, cx: &mut Context<MmwmWindow>) -> Stateful<Div> {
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

impl MmwmWindow {
    pub(crate) fn on_new_chat(&mut self, _: &NewChat, window: &mut Window, cx: &mut Context<Self>) {
        self.new_chat(None, window, cx);
    }

    pub(crate) fn on_quick_switch(&mut self, _: &QuickSwitch, window: &mut Window, cx: &mut Context<Self>) {
        self.toggle_quick_switch(window, cx);
    }

    pub(crate) fn on_add_to_queue(&mut self, _: &AddToQueue, window: &mut Window, cx: &mut Context<Self>) {
        let folder = self.current_folder();
        self.add_draft_to_queue(folder, window, cx);
    }

    pub(crate) fn on_show_needs_you(&mut self, _: &ShowNeedsYou, window: &mut Window, cx: &mut Context<Self>) {
        self.go_to(Page::NeedsYou, window, cx);
    }

    pub(crate) fn on_toggle_sidebar(&mut self, _: &ToggleSidebar, _: &mut Window, cx: &mut Context<Self>) {
        self.show_sidebar = !self.show_sidebar;
        cx.notify();
    }

    pub(crate) fn on_toggle_right_panel(&mut self, _: &ToggleRightPanel, _: &mut Window, cx: &mut Context<Self>) {
        self.show_right_panel = !self.show_right_panel;
        cx.notify();
    }

    pub(crate) fn on_go_back(&mut self, _: &GoBack, window: &mut Window, cx: &mut Context<Self>) {
        self.go_back(window, cx);
    }

    pub(crate) fn on_go_forward(&mut self, _: &GoForward, window: &mut Window, cx: &mut Context<Self>) {
        self.go_forward(window, cx);
    }
}
