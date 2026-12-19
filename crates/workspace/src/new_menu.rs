//! The "+" at the right end of the thread tabs bar: a new chat, or a new terminal tab with the agent launcher.

use claude_panel::ClaudePanelEvent;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::Sizable as _;
use gpui_kit::*;

use crate::MiraiWindow;
use crate::new_terminal_tab::NEW_TERMINAL_TAB;
use crate::terminal_thread_rows::tab_id;

impl MiraiWindow {
    pub(crate) fn render_new_thread_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity();
        Button::new("thread-new").ghost().with_size(ui::ICON_BUTTON).icon(ui::mirai_icon("plus")).tooltip("New chat or terminal").dropdown_menu(move |menu, _, _| {
            let chat_view = view.clone();
            let team_view = view.clone();
            let terminal_view = view.clone();
            menu.item(PopupMenuItem::new("New chat").on_click(move |_, _, cx| chat_view.update(cx, |this, cx| this.new_thread(None, cx))))
                .item(PopupMenuItem::new("New team").on_click(move |_, window, cx| team_view.update(cx, |this, cx| this.open_team_setup(window, cx))))
                .item(PopupMenuItem::new("New terminal").on_click(move |_, window, cx| terminal_view.update(cx, |this, cx| this.open_terminal_launcher(window, cx))))
        })
    }

    /// Opens a "New terminal" thread tab that shows the agent launcher.
    fn open_terminal_launcher(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_new_terminal_tab(window, cx);
    }

    pub(crate) fn on_claude_panel_event(&mut self, event: &ClaudePanelEvent, cx: &mut Context<Self>) {
        let ClaudePanelEvent::TerminalThreadStarted(thread) = event else { return };
        let thread_tab_id = tab_id(&thread.id);
        self.terminal_threads.add(thread.clone());
        if self.new_terminal_tab_is_open() {
            self.close_thread_tab(NEW_TERMINAL_TAB, cx);
        }
        self.open_thread(thread_tab_id, cx);
    }
}
