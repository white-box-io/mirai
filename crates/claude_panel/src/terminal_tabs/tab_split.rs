//! A terminal tab split into two panes: the tab's own terminal plus one extra shell beside or under it.

use gpui_kit::component::resizable::{h_resizable, resizable_panel, v_resizable};

use super::*;

pub(crate) struct TabSplit {
    view: Entity<terminal::TerminalView>,
    down: bool,
    _subscription: Subscription,
}

impl ClaudePanel {
    fn split_command(&self, tab: &TerminalTab) -> Option<terminal::TerminalCommand> {
        if let Some(custom) = &tab.custom {
            return Some(custom.command.clone());
        }
        let folder = match &tab.project {
            Some((folder, _)) => folder.clone(),
            None => self.shell_folder(),
        };
        self.default_shell_command(&folder)
    }

    pub(crate) fn split_active_tab(&mut self, down: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.terminal_tabs.get(self.active_terminal_tab) else { return };
        if tab.view.is_none() || tab.split.is_some() {
            return;
        }
        let Some(command) = self.split_command(tab) else { return };
        let view = cx.new(|cx| terminal::TerminalView::new(command, cx));
        let subscription = cx.subscribe(&view, |_, _, _: &terminal::TerminalEvent, cx| cx.notify());
        let focus_handle = view.read(cx).focus_handle(cx);
        self.terminal_tabs[self.active_terminal_tab].split = Some(TabSplit { view, down, _subscription: subscription });
        window.focus(&focus_handle, cx);
        cx.notify();
    }

    /// Closes the focused pane of the active tab when it has two. False when the tab has one pane.
    pub(crate) fn close_focused_pane(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(tab) = self.terminal_tabs.get_mut(self.active_terminal_tab) else { return false };
        let Some(split) = tab.split.take() else { return false };
        let split_focused = split.view.read(cx).focus_handle(cx).contains_focused(window, cx);
        if !split_focused {
            tab.view = Some(split.view);
            tab._subscription = Some(split._subscription);
        }
        self.focus_active_terminal(window, cx);
        cx.notify();
        true
    }

    pub(crate) fn on_split_terminal_right(&mut self, _: &SplitTerminalRight, window: &mut Window, cx: &mut Context<Self>) {
        self.split_active_tab(false, window, cx);
    }

    pub(crate) fn on_split_terminal_down(&mut self, _: &SplitTerminalDown, window: &mut Window, cx: &mut Context<Self>) {
        self.split_active_tab(true, window, cx);
    }

    pub(crate) fn split_buttons(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let right = Button::new("claude-terminal-split-right")
            .ghost()
            .with_size(ui::ICON_BUTTON)
            .icon(ui::mirai_icon("split"))
            .tooltip("Split right")
            .on_click(cx.listener(|this, _, window, cx| this.split_active_tab(false, window, cx)));
        let down = Button::new("claude-terminal-split-down")
            .ghost()
            .with_size(ui::ICON_BUTTON)
            .icon(ui::mirai_icon("layout"))
            .tooltip("Split down")
            .on_click(cx.listener(|this, _, window, cx| this.split_active_tab(true, window, cx)));
        h_flex().gap_1().flex_none().child(right).child(down)
    }

    /// The active tab's panes: one view, or two with a draggable divider.
    pub(crate) fn render_tab_panes(&self, view: Entity<terminal::TerminalView>) -> AnyElement {
        let Some(tab) = self.terminal_tabs.get(self.active_terminal_tab) else { return div().child(view).into_any_element() };
        let Some(split) = &tab.split else { return div().size_full().child(view).into_any_element() };
        let id = format!("claude-terminal-split-{}", tab.number);
        let group = if split.down { v_resizable(id) } else { h_resizable(id) };
        group
            .child(resizable_panel().child(div().size_full().child(view)))
            .child(resizable_panel().child(div().size_full().child(split.view.clone())))
            .into_any_element()
    }
}
