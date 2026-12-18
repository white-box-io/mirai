use super::*;

impl ClaudePanel {
    pub(crate) fn new_terminal_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let project = self.current_project();
        self.new_terminal_tab_in(project, window, cx);
    }

    pub(crate) fn new_terminal_tab_in(&mut self, project: Option<SessionProject>, window: &mut Window, cx: &mut Context<Self>) {
        let cli = self.leader_cli;
        let account = self.leader_account.clone().filter(|_| cli != LeaderCli::Claude);
        self.new_terminal_tab_for(cli, account, project, window, cx);
    }

    pub(crate) fn new_terminal_tab_for(&mut self, cli: LeaderCli, account: Option<LeaderAccount>, project: Option<SessionProject>, window: &mut Window, cx: &mut Context<Self>) {
        self.terminal_counter += 1;
        let tab = TerminalTab {
            view: None,
            number: self.terminal_counter,
            cli,
            account,
            project,
            current_model: None,
            claude_session: if cli == LeaderCli::Claude { new_claude_session(cli) } else { None },
            cline_session: None,
            codex_session: None,
            thread_id: None,
            in_thread_view: false,
            resume_on_start: false,
            custom: None,
            starting: false,
            cline_watch: None,
            _subscription: None,
            split: None,
        };
        self.push_and_start_tab(tab, window, cx);
    }

    /// A tab that runs `program args` in `folder` (an ssh session). Shown right away.
    pub(crate) fn open_command_tab(&mut self, title: String, program: String, args: Vec<String>, folder: String, window: &mut Window, cx: &mut Context<Self>) {
        let command = terminal::TerminalCommand { program, args, cwd: crate::shell_picker::terminal_cwd(&folder), env: crate::shell_picker::terminal_env() };
        self.open_terminal_command_tab(title, command, window, cx);
    }

    /// A tab that runs an already built command. Shown right away.
    pub(crate) fn open_terminal_command_tab(&mut self, title: String, command: terminal::TerminalCommand, window: &mut Window, cx: &mut Context<Self>) {
        self.terminal_counter += 1;
        let tab = TerminalTab {
            view: None,
            number: self.terminal_counter,
            cli: LeaderCli::Claude,
            account: None,
            project: None,
            current_model: None,
            claude_session: None,
            cline_session: None,
            codex_session: None,
            thread_id: None,
            in_thread_view: false,
            resume_on_start: false,
            custom: Some(CustomCommand { title, command }),
            starting: false,
            cline_watch: None,
            _subscription: None,
            split: None,
        };
        self.push_and_start_tab(tab, window, cx);
    }

    pub(crate) fn push_and_start_tab(&mut self, tab: TerminalTab, window: &mut Window, cx: &mut Context<Self>) {
        self.terminal_tabs.push(tab);
        let index = self.terminal_tabs.len() - 1;
        if self.start_tab_process(index, cx) {
            self.launcher = None;
            self.active_terminal_tab = index;
            self.focus_active_terminal(window, cx);
        } else {
            self.terminal_tabs.pop();
        }
        self.save_layout();
        cx.notify();
    }

    /// Replaces the active tab's session with a fresh one; the tab keeps its place, number, CLI and account.
    pub(crate) fn restart_active_terminal_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let index = self.active_terminal_tab;
        let Some(tab) = self.terminal_tabs.get_mut(index) else {
            if self.shell_only {
                return self.open_default_shell(window, cx);
            }
            return self.new_terminal_tab(window, cx);
        };
        tab.view = None;
        tab.split = None;
        tab._subscription = None;
        tab.resume_on_start = false;
        if tab.cli == LeaderCli::Claude {
            tab.claude_session = new_claude_session(tab.cli);
        } else if tab.cli == LeaderCli::Cline {
            tab.cline_session = None;
        }
        if self.start_tab_process(index, cx) {
            self.focus_active_terminal(window, cx);
        }
        self.save_layout();
        cx.notify();
    }

    pub(super) fn close_terminal_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if index >= self.terminal_tabs.len() {
            return;
        }
        self.terminal_tabs.remove(index);
        if index < self.active_terminal_tab {
            self.active_terminal_tab -= 1;
        }
        self.active_terminal_tab = self.active_terminal_tab.min(self.terminal_tabs.len().saturating_sub(1));
        if self.terminal_tabs.is_empty() && self.shell_only {
            // The bottom panel closes this terminal's tab; it would only open a new shell again.
            cx.emit(crate::ClaudePanelEvent::ShellPanelEmpty);
        } else if self.terminal_tabs.is_empty() {
            self.show_launcher(window, cx);
        } else {
            self.ensure_active_started(cx);
            self.focus_active_terminal(window, cx);
        }
        self.save_layout();
        cx.notify();
    }

    pub(crate) fn select_terminal_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if index < self.terminal_tabs.len() {
            self.launcher = None;
            self.active_terminal_tab = index;
            self.ensure_active_started(cx);
            self.focus_active_terminal(window, cx);
            self.save_layout();
            cx.notify();
        }
    }

    pub(super) fn step_terminal_tab(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.terminal_tabs.len();
        let steps = (1..count).map(|step| if forward { (self.active_terminal_tab + step) % count } else { (self.active_terminal_tab + count - step) % count });
        let next = steps.into_iter().find(|index| !self.terminal_tabs[*index].in_thread_view);
        if let Some(next) = next {
            self.select_terminal_tab(next, window, cx);
        }
    }

    pub(crate) fn has_dock_tabs(&self) -> bool {
        self.terminal_tabs.iter().any(|tab| !tab.in_thread_view)
    }

    /// Moves the tab of the thread shown in the thread area out of the dock, then keeps the active tab visible.
    pub fn sync_dock_tabs(&mut self) {
        let page_thread = self.page_thread.borrow().clone();
        let mut changed = false;
        for tab in &mut self.terminal_tabs {
            if !tab.in_thread_view && tab.thread_id.is_some() && tab.thread_id == page_thread {
                tab.in_thread_view = true;
                changed = true;
            }
        }
        let count = self.terminal_tabs.len();
        let active = self.active_terminal_tab;
        let next_visible = (0..count).map(|step| (active + step) % count.max(1)).find(|index| !self.terminal_tabs[*index].in_thread_view);
        if let Some(index) = next_visible {
            self.active_terminal_tab = index;
        }
        if changed {
            self.save_layout();
        }
    }

    pub(super) fn showing_terminal(&self) -> bool {
        true
    }

    pub(crate) fn on_new_terminal_tab(&mut self, _: &NewTerminalTab, window: &mut Window, cx: &mut Context<Self>) {
        if self.shell_only {
            self.open_default_shell(window, cx);
        } else if self.showing_terminal() {
            self.show_launcher(window, cx);
        }
    }

    pub(crate) fn on_close_terminal_tab(&mut self, _: &CloseTerminalTab, window: &mut Window, cx: &mut Context<Self>) {
        if !self.showing_terminal() {
            return;
        }
        if self.close_focused_pane(window, cx) {
            return;
        }
        self.close_terminal_tab(self.active_terminal_tab, window, cx);
    }

    pub(crate) fn on_next_terminal_tab(&mut self, _: &NextTerminalTab, window: &mut Window, cx: &mut Context<Self>) {
        if self.showing_terminal() {
            self.step_terminal_tab(true, window, cx);
        }
    }

    pub(crate) fn on_previous_terminal_tab(&mut self, _: &PreviousTerminalTab, window: &mut Window, cx: &mut Context<Self>) {
        if self.showing_terminal() {
            self.step_terminal_tab(false, window, cx);
        }
    }

    pub(super) fn terminal_tab_title(&self, tab: &TerminalTab, cx: &App) -> String {
        if let Some(custom) = &tab.custom {
            return custom.title.clone();
        }
        let view_title = tab.view.as_ref().map(|view| view.read(cx).title().to_string()).unwrap_or_default();
        let title = view_title.trim().trim_start_matches(|character: char| !character.is_alphanumeric()).trim();
        let cli_name = tab.cli.label();
        let base = match &tab.project {
            Some((_, name)) => format!("{name} · {cli_name} {}", tab.number),
            None => format!("{cli_name} {}", tab.number),
        };
        if tab.cli.is_generic_title(title) { base } else { format!("{base} · {title}") }
    }

    /// The panel's own tab row, only when it holds more than one terminal. New terminals, shells and
    /// closing live on the bottom panel's row; split stays on its keyboard shortcuts.
    pub(crate) fn render_terminal_tab_strip(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let theme = cx.theme().clone();
        let titles: Vec<(usize, String)> = self.terminal_tabs.iter().enumerate().filter(|(_, tab)| !tab.in_thread_view).map(|(index, tab)| (index, self.terminal_tab_title(tab, cx))).collect();
        if titles.len() <= 1 {
            return None;
        }
        let active = self.active_terminal_tab;
        let tabs: Vec<AnyElement> = titles
            .into_iter()
            .map(|(index, title)| self.render_terminal_tab_item(index, title, index == active, cx).into_any_element())
            .collect();
        let strip = h_flex()
            .h(theme::sizes::TAB_BAR_HEIGHT)
            .w_full()
            .flex_none()
            .bg(theme.tab_bar)
            .border_b_1()
            .border_color(theme.border)
            .child(h_flex().id("claude-terminal-tabs").flex_1().min_w_0().h_full().overflow_x_scroll().children(tabs))
            .into_any_element();
        Some(strip)
    }

    pub(super) fn render_terminal_tab_item(&mut self, index: usize, title: String, active: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let group = SharedString::from(format!("claude-terminal-tab-{index}"));
        ui::draggable_tab(tab_shell(SharedString::from(format!("claude-terminal-tab-{index}")), active, &theme), "terminal-tabs", index, title.clone())
            .on_drop(cx.listener(move |this, dragged: &ui::DraggedTab, _, cx| {
                if dragged.strip == "terminal-tabs" {
                    this.active_terminal_tab = ui::reorder_tabs(&mut this.terminal_tabs, this.active_terminal_tab, dragged.index, index);
                    this.save_layout();
                    cx.notify();
                }
            }))
            .group(group.clone())
            .child(div().min_w_0().truncate().child(title))
            .child(close_slot(index, active, group, cx))
            .on_click(cx.listener(move |this, _, window, cx| this.select_terminal_tab(index, window, cx)))
    }
}
