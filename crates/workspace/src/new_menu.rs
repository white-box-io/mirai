//! The "+" at the right end of the thread tabs bar: a new chat, a new terminal tab with the agent
//! launcher, or one more tab of an extension (Claude Code, Antigravity, ...).

use claude_panel::ClaudePanelEvent;
use ext_host_ui::ViewContainer;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::Sizable as _;
use gpui_kit::*;

use crate::MiraiWindow;
use crate::new_terminal_tab::NEW_TERMINAL_TAB;
use crate::terminal_thread_rows::tab_id;

/// Each extension with a view: a pick opens a new tab of it, also when one is open already.
fn add_extension_items(menu: PopupMenu, extensions: Vec<(usize, ViewContainer)>, view: &Entity<MiraiWindow>) -> PopupMenu {
    if extensions.is_empty() {
        return menu;
    }
    extensions.into_iter().fold(menu.separator().label("Extensions"), |menu, (_, container)| {
        let view = view.clone();
        menu.item(PopupMenuItem::new(container.title).on_click(move |_, _, cx| view.update(cx, |this, cx| this.open_new_dock_ext(container.id.clone(), cx))))
    })
}

impl MiraiWindow {
    pub(crate) fn render_new_thread_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity();
        Button::new("thread-new").ghost().with_size(ui::ICON_BUTTON).icon(ui::mirai_icon("plus")).tooltip("New chat, terminal or extension").dropdown_menu(move |menu, _, cx| {
            let chat_view = view.clone();
            let team_view = view.clone();
            let terminal_view = view.clone();
            let extensions = view.read(cx).ext_containers(cx);
            let menu = menu.item(PopupMenuItem::new("New chat").on_click(move |_, _, cx| chat_view.update(cx, |this, cx| this.new_thread(None, cx))))
                .item(PopupMenuItem::new("New team").on_click(move |_, window, cx| team_view.update(cx, |this, cx| this.open_team_setup(window, cx))))
                .item(PopupMenuItem::new("New terminal").on_click(move |_, window, cx| terminal_view.update(cx, |this, cx| this.open_terminal_launcher(window, cx))));
            add_extension_items(menu, extensions, &view)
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
