//! mmwm's keys: Ctrl+N new chat, Ctrl+K quick switch, Ctrl+Q add the draft to the queue, Ctrl+B side bar,
//! Ctrl+Alt+B right panel, Alt+Left / Alt+Right back and forward. They work only in the mmwm window.

use gpui_kit::*;

use super::MmwmWindow;
use super::nav::Page;

actions!(mmwm, [NewChat, QuickSwitch, AddToQueue, ShowNeedsYou, ToggleSidebar, ToggleRightPanel, GoBack, GoForward]);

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
    ]);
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
