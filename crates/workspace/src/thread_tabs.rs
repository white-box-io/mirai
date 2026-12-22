//! Open threads as tabs in the chat panel: open, switch, close, cycle, and restore after a restart.
//! The panel shows the open project's tabs only (see `project_focus`).

use agent::thread::ThreadState;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;
use ui::kit::shell::tabs::{tab_label, tab_strip_row, terminal_tab_icon, thread_tab_close_slot, thread_tab_spinner};

use crate::MiraiWindow;
use crate::keymap::PreviousThreadTab;
use crate::agent_team::is_new_team_tab;
use crate::new_terminal_tab::is_new_terminal_tab;

/// A tab that is not a stored thread: "New terminal" or "New team". Always alive, never saved.
pub(crate) fn is_placeholder_tab(thread_id: &str) -> bool {
    is_new_terminal_tab(thread_id) || is_new_team_tab(thread_id)
}

struct TabInfo {
    id: String,
    title: String,
    running: bool,
}

impl MiraiWindow {
    pub(crate) fn restore_thread_tabs(&mut self) {
        let saved = agent::store::load_preferences().open_threads;
        let hub = self.hub.read();
        let mut tabs: Vec<String> = saved.into_iter().filter(|id| self.tab_is_alive(&hub, id)).collect();
        drop(hub);
        if let Some(selected) = &self.selected_thread {
            if !tabs.contains(selected) {
                tabs.push(selected.clone());
            }
        }
        self.thread_tabs = tabs;
    }

    /// A hub thread that is not archived, or a terminal thread that is still stored.
    fn tab_is_alive(&self, hub: &hub::Hub, thread_id: &str) -> bool {
        if is_placeholder_tab(thread_id) {
            return true;
        }
        match crate::terminal_thread_rows::raw_id(thread_id) {
            Some(_) => self.terminal_threads.is_alive(thread_id),
            None => hub.thread(thread_id).is_some_and(|thread| !thread.archived),
        }
    }

    pub(crate) fn add_thread_tab(&mut self, thread_id: &str) {
        if !self.thread_tabs.iter().any(|id| id == thread_id) {
            self.thread_tabs.push(thread_id.to_string());
            self.save_thread_tabs();
        }
    }

    fn save_thread_tabs(&self) {
        let mut preferences = agent::store::load_preferences();
        preferences.open_threads = self.thread_tabs.iter().filter(|id| !is_placeholder_tab(id)).cloned().collect();
        agent::store::save_preferences(&preferences);
    }

    /// Archived or deleted threads lose their tab. Runs only after the hub changed.
    pub(crate) fn prune_thread_tabs(&mut self) {
        let revision = self.hub.revision();
        if self.tabs_pruned_revision == Some(revision) {
            return;
        }
        self.tabs_pruned_revision = Some(revision);
        let hub = self.hub.read();
        let live: std::collections::HashSet<&str> = hub.threads.iter().filter(|thread| !thread.archived).map(|thread| thread.id.as_str()).collect();
        let before = self.thread_tabs.len();
        let alive: Vec<String> = self
            .thread_tabs
            .iter()
            .filter(|id| {
                if is_placeholder_tab(id) {
                    return true;
                }
                match crate::terminal_thread_rows::raw_id(id) {
                    Some(_) => self.terminal_threads.is_alive(id),
                    None => live.contains(id.as_str()),
                }
            })
            .cloned()
            .collect();
        drop(hub);
        if alive.len() != before {
            self.thread_tabs = alive;
            self.save_thread_tabs();
        }
    }

    pub(crate) fn close_thread_tab(&mut self, thread_id: &str, cx: &mut Context<Self>) {
        let Some(position) = self.thread_tabs.iter().position(|id| id == thread_id) else { return };
        self.thread_tabs.remove(position);
        if is_new_terminal_tab(thread_id) {
            self.claude_panel.update(cx, |panel, cx| panel.close_page_launcher(cx));
        }
        if is_new_team_tab(thread_id) {
            self.forget_new_team_page();
        }
        if self.selected_thread.as_deref() == Some(thread_id) {
            // The next tab of the same project, so closing a tab never switches project.
            let shown = self.shown_thread_tabs();
            let after = self.thread_tabs[position..].iter().find(|id| shown.contains(id));
            let before = self.thread_tabs[..position].iter().rev().find(|id| shown.contains(id));
            self.selected_thread = after.or(before).cloned();
            self.show_changes = false;
            self.last_item_count = 0;
        }
        self.save_thread_tabs();
        cx.notify();
    }

    pub(crate) fn close_active_thread_tab(&mut self, cx: &mut Context<Self>) {
        // An extension tab is the active one in the row: close that, not the thread hidden behind it.
        if self.chat_open
            && let Some(index) = self.dock_ext
        {
            self.close_dock_ext_tab(index, cx);
            return;
        }
        if let Some(active) = self.selected_thread.clone() {
            self.close_thread_tab(&active, cx);
        }
    }

    pub(crate) fn cycle_thread_tab(&mut self, step: isize, cx: &mut Context<Self>) {
        let shown = self.shown_thread_tabs();
        let count = shown.len() as isize;
        if count < 2 {
            return;
        }
        let current = self.selected_thread.as_ref().and_then(|active| shown.iter().position(|id| id == active)).unwrap_or(0) as isize;
        let next = shown[(current + step).rem_euclid(count) as usize].clone();
        self.open_thread(next, cx);
    }

    pub(crate) fn on_previous_thread_tab(&mut self, _: &PreviousThreadTab, _: &mut Window, cx: &mut Context<Self>) {
        self.cycle_thread_tab(-1, cx);
    }

    fn tab_infos(&self) -> Vec<TabInfo> {
        let shown = self.shown_thread_tabs();
        let hub = self.hub.read();
        shown
            .iter()
            .filter_map(|id| {
                if is_new_terminal_tab(id) {
                    return Some(TabInfo { id: id.clone(), title: "New terminal".into(), running: false });
                }
                if is_new_team_tab(id) {
                    return Some(TabInfo { id: id.clone(), title: "New team".into(), running: false });
                }
                match self.terminal_threads.find(id) {
                    Some(terminal) => Some(TabInfo { id: id.clone(), title: terminal.title.clone(), running: false }),
                    None => hub.thread(id).map(|thread| TabInfo { id: id.clone(), title: thread.title.clone(), running: thread.state == ThreadState::Running }),
                }
            })
            .collect()
    }

    /// The chat panel's tab row: the thread tabs, then the extension containers opened on the right panel.
    pub(crate) fn render_thread_tabs(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let mut tabs: Vec<AnyElement> = self.tab_infos().into_iter().enumerate().map(|(index, info)| self.render_thread_tab(index, info, cx).into_any_element()).collect();
        let ext_tabs = self.render_dock_ext_tabs(cx);
        if tabs.is_empty() && !ext_tabs.is_empty() {
            tabs.push(self.render_dock_chat_tab(cx));
        }
        tab_strip_row("thread-tabs").children(tabs).children(ext_tabs)
    }

    fn render_thread_tab(&self, index: usize, info: TabInfo, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let active = self.dock_ext.is_none() && self.selected_thread.as_deref() == Some(info.id.as_str());
        let group = SharedString::from(format!("thread-tab-{index}"));
        let open_id = info.id.clone();
        let middle_id = info.id.clone();
        let close_id = info.id.clone();
        let spinner = info.running.then(thread_tab_spinner);
        let terminal_icon = is_new_terminal_tab(&info.id).then(|| terminal_tab_icon(&theme));
        let view = cx.entity();
        let on_close = Box::new(move |_: &mut Window, cx: &mut App| view.update(cx, |this, cx| this.close_thread_tab(&close_id, cx)));
        let close = thread_tab_close_slot(index, active, group.clone(), &theme, on_close);
        crate::file_tabs::tab_shell(SharedString::from(format!("thread-tab-{index}")), active, &theme)
            .group(group)
            .children(spinner)
            .children(terminal_icon)
            .child(tab_label(info.title, false))
            .child(close)
            .on_click(cx.listener(move |this, _, _, cx| this.open_thread(open_id.clone(), cx)))
            .on_mouse_up(MouseButton::Middle, cx.listener(move |this, _, _, cx| this.close_thread_tab(&middle_id, cx)))
    }
}
