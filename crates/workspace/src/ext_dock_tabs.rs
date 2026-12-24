//! Extension tabs in the right panel, next to the chat tabs. A tab belongs to the project it was opened in and has an
//! extension host of its own running in that project, so one extension (Claude Code, Antigravity, ...) can be open
//! several times. Switching project shows that project's tabs; the others stay hidden and keep running until closed.

use std::collections::HashMap;
use std::path::PathBuf;

use ext_host_ui::{ExtHost, ExtHostEvent, ViewContainer};
use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::*;
use ui::kit::shell::tabs::{tab_label, thread_tab_close_slot};

use crate::MiraiWindow;
use crate::ext_dock_tabs_saved::SavedDockTabs;
use crate::project_focus::normalize_folder;

pub(crate) struct DockExtTab {
    pub id: u32,
    /// The view container it shows, by id.
    pub container: String,
    /// The project it was opened in.
    pub folder: String,
    /// 1 for the project's first tab of this container, then 2, 3...
    pub number: usize,
    /// Its extension host, started the first time the tab shows.
    pub host: Option<Entity<ExtHost>>,
    subscriptions: Vec<Subscription>,
}

/// What the tabs need besides the list itself.
#[derive(Default)]
pub(crate) struct DockExtMemory {
    next_id: u32,
    /// Normalized project folder → the extension tab in front there last; absent = the chat.
    pub last_active: HashMap<String, u32>,
    /// The project whose tabs show now, normalized.
    project: String,
    /// A thread was opened on purpose: the chat shows after the project switch, not the extension tab.
    chat_wanted: bool,
    /// Tabs saved last session, put back once extension contributions are read.
    pub pending: Option<SavedDockTabs>,
    /// The tabs as last written to disk.
    pub written: Option<SavedDockTabs>,
}

impl DockExtMemory {
    pub(crate) fn load() -> Self {
        DockExtMemory { pending: crate::ext_dock_tabs_saved::load_saved_dock_tabs(), ..Default::default() }
    }
}

/// A tab in the row now.
pub(crate) struct ShownDockTab {
    pub id: u32,
    title: String,
    icon: Option<PathBuf>,
}

/// The lowest number no open tab has.
fn free_number(taken: &[usize]) -> usize {
    (1..).find(|number| !taken.contains(number)).unwrap_or(1)
}

fn tab_title(title: &str, number: usize) -> String {
    if number == 1 { title.to_string() } else { format!("{title} {number}") }
}

impl MiraiWindow {
    fn container_by_id(&self, id: &str, cx: &App) -> Option<ViewContainer> {
        self.ext_host.read(cx).contributions.containers.iter().find(|container| container.id == id).cloned()
    }

    pub(crate) fn dock_ext_tab(&self, id: u32) -> Option<&DockExtTab> {
        self.dock_ext_tabs.iter().find(|tab| tab.id == id)
    }

    fn tab_in_open_project(&self, tab: &DockExtTab) -> bool {
        normalize_folder(&tab.folder) == normalize_folder(&self.project_root)
    }

    /// The container of the extension tab in front.
    pub(crate) fn active_dock_container(&self) -> Option<&str> {
        self.dock_ext.and_then(|id| self.dock_ext_tab(id)).map(|tab| tab.container.as_str())
    }

    /// Every extension host of this window: the shared one, then the open tabs' own.
    pub(crate) fn all_ext_hosts(&self) -> Vec<Entity<ExtHost>> {
        std::iter::once(self.ext_host.clone()).chain(self.dock_ext_tabs.iter().filter_map(|tab| tab.host.clone())).collect()
    }

    /// Adds a tab without showing it. `number` is kept when a saved tab comes back.
    pub(crate) fn add_dock_ext_tab(&mut self, container: String, folder: String, number: Option<usize>) -> u32 {
        let project = normalize_folder(&folder);
        let taken: Vec<usize> = self.dock_ext_tabs.iter().filter(|tab| tab.container == container && normalize_folder(&tab.folder) == project).map(|tab| tab.number).collect();
        let number = number.filter(|number| !taken.contains(number)).unwrap_or_else(|| free_number(&taken));
        self.dock_ext_memory.next_id += 1;
        let id = self.dock_ext_memory.next_id;
        self.dock_ext_tabs.push(DockExtTab { id, container, folder, number, host: None, subscriptions: Vec::new() });
        id
    }

    /// One more tab of the container in the open project (the + menu).
    pub(crate) fn open_new_dock_ext(&mut self, container: String, cx: &mut Context<Self>) {
        let id = self.add_dock_ext_tab(container, self.project_root.clone(), None);
        self.select_dock_ext(id, cx);
        self.save_layout_now();
    }

    /// The open project's tab of the container: the one in front, else the newest, else a new one.
    pub(crate) fn show_dock_ext(&mut self, container: String, cx: &mut Context<Self>) {
        let in_front = self.dock_ext.filter(|_| self.active_dock_container() == Some(container.as_str()));
        let newest = self.dock_ext_tabs.iter().rev().find(|tab| tab.container == container && self.tab_in_open_project(tab)).map(|tab| tab.id);
        match in_front.or(newest) {
            Some(id) => {
                self.select_dock_ext(id, cx);
                self.save_layout_now();
            }
            None => self.open_new_dock_ext(container, cx),
        }
    }

    pub(crate) fn select_dock_ext(&mut self, id: u32, cx: &mut Context<Self>) {
        self.dock_ext = Some(id);
        self.chat_open = true;
        cx.notify();
    }

    /// The open project's tabs whose extension is still installed.
    pub(crate) fn open_dock_ext_tabs(&self, cx: &App) -> Vec<ShownDockTab> {
        self.dock_ext_tabs
            .iter()
            .filter(|tab| self.tab_in_open_project(tab))
            .filter_map(|tab| self.container_by_id(&tab.container, cx).map(|container| ShownDockTab { id: tab.id, title: tab_title(&container.title, tab.number), icon: container.icon }))
            .collect()
    }

    /// Closes tab `id` and stops its extension host. When it was in front, the project's tab after it shows, else the
    /// one before, else the chat.
    pub(crate) fn close_dock_ext_tab(&mut self, id: u32, cx: &mut Context<Self>) {
        let Some(position) = self.dock_ext_tabs.iter().position(|tab| tab.id == id) else { return };
        if self.dock_ext == Some(id) {
            let shown: Vec<u32> = self.open_dock_ext_tabs(cx).into_iter().map(|tab| tab.id).collect();
            let at = shown.iter().position(|open| *open == id);
            self.dock_ext = at.and_then(|at| shown.get(at + 1).or_else(|| at.checked_sub(1).and_then(|before| shown.get(before)))).copied();
        }
        let closed = self.dock_ext_tabs.remove(position);
        self.dock_ext_memory.last_active.retain(|_, active| *active != id);
        if let Some(host) = &closed.host {
            self.close_panels_of(host, cx);
        }
        cx.notify();
    }

    /// A thread opens: the chat shows, also when that switches project.
    pub(crate) fn show_chat_over_dock_ext(&mut self) {
        self.dock_ext = None;
        self.dock_ext_memory.chat_wanted = true;
    }

    /// A project was picked, not a thread: the extension tab that was in front there comes back.
    pub(crate) fn return_to_dock_ext(&mut self) {
        self.dock_ext_memory.chat_wanted = false;
    }

    /// Every frame: after a project switch the new project's last tab is in front again; otherwise the tab in front is
    /// remembered as the open project's. While a switch is pending the open thread already belongs to the next project.
    pub(crate) fn follow_dock_project(&mut self, cx: &App) {
        if self.project_focus.root_switch_pending.is_some() {
            return;
        }
        let project = normalize_folder(&self.project_root);
        let chat_wanted = std::mem::take(&mut self.dock_ext_memory.chat_wanted);
        if project != self.dock_ext_memory.project {
            self.dock_ext = self.dock_ext_memory.last_active.get(&project).copied().filter(|_| !chat_wanted);
            self.dock_ext_memory.project = project.clone();
        }
        if let Some(id) = self.dock_ext
            && !self.open_dock_ext_tabs(cx).iter().any(|tab| tab.id == id)
        {
            self.dock_ext = None;
        }
        match self.dock_ext {
            Some(id) => self.dock_ext_memory.last_active.insert(project, id),
            None => self.dock_ext_memory.last_active.remove(&project),
        };
    }

    /// The tab's extension host, started in the tab's project the first time.
    fn ensure_dock_ext_host(&mut self, id: u32, window: &mut Window, cx: &mut Context<Self>) -> Option<Entity<ExtHost>> {
        let tab = self.dock_ext_tab(id)?;
        if let Some(host) = &tab.host {
            return Some(host.clone());
        }
        let folders = if tab.folder.is_empty() { Vec::new() } else { vec![PathBuf::from(&tab.folder)] };
        let extension_id = self.container_by_id(&tab.container, cx)?.extension_id;
        let host = ExtHost::for_tab(&self.ext_host, extension_id, cx);
        host.update(cx, |host, cx| host.ensure_started(folders, cx));
        let subscriptions = vec![
            cx.subscribe_in(&host, window, move |this, host, event: &ExtHostEvent, window, cx| this.on_dock_ext_event(id, host, event, window, cx)),
            cx.observe(&host, |_, _, cx| cx.notify()),
        ];
        let tab = self.dock_ext_tabs.iter_mut().find(|tab| tab.id == id)?;
        tab.host = Some(host.clone());
        tab.subscriptions = subscriptions;
        Some(host)
    }

    /// A tab's extension asks to be shown: its own tab comes to the front, unless it belongs to another project.
    fn on_dock_ext_event(&mut self, id: u32, host: &Entity<ExtHost>, event: &ExtHostEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !matches!(event, ExtHostEvent::RevealContainer(_)) {
            return self.on_ext_host_event(host, event, window, cx);
        }
        if self.dock_ext_tab(id).is_some_and(|tab| self.tab_in_open_project(tab)) {
            self.select_dock_ext(id, cx);
        }
    }

    /// The open extension tabs, drawn like the thread tabs beside them: the extension's icon, its title, an x.
    pub(crate) fn render_dock_ext_tabs(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        self.open_dock_ext_tabs(cx).into_iter().map(|tab| self.render_dock_ext_tab(tab, cx)).collect()
    }

    fn render_dock_ext_tab(&self, tab: ShownDockTab, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let ShownDockTab { id, title, icon } = tab;
        let active = self.dock_ext == Some(id);
        let group = SharedString::from(format!("dock-ext-tab-{id}"));
        let color = if active { theme.foreground } else { theme.muted_foreground };
        let icon = crate::extension_glue::ext_activity_icon(icon.as_deref(), color, px(14.));
        let view = cx.entity();
        let on_close = Box::new(move |_: &mut Window, cx: &mut App| view.update(cx, |this, cx| this.close_dock_ext_tab(id, cx)));
        let close = thread_tab_close_slot(DOCK_EXT_CLOSE_ID_BASE + id as usize, active, group.clone(), &theme, on_close);
        crate::file_tabs::tab_shell(group.clone(), active, &theme)
            .group(group)
            .child(div().flex_none().child(icon))
            .child(tab_label(title.clone(), false))
            .child(close)
            .tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(title.clone()).build(window, cx))
            .on_click(cx.listener(move |this, _, _, cx| this.select_dock_ext(id, cx)))
            .on_mouse_up(MouseButton::Middle, cx.listener(move |this, _, _, cx| this.close_dock_ext_tab(id, cx)))
            .into_any_element()
    }

    /// A "Chat" tab for when the right panel has extension tabs but no thread tabs, so there is a way back.
    pub(crate) fn render_dock_chat_tab(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        crate::file_tabs::tab_shell(SharedString::from("dock-chat-tab"), self.dock_ext.is_none(), &theme)
            .child(tab_label("Chat", false))
            .on_click(cx.listener(|this, _, _, cx| {
                this.dock_ext = None;
                this.chat_open = true;
                cx.notify();
            }))
            .into_any_element()
    }

    /// The right panel while an extension tab is in front: the same tab row as the chat (threads, then extensions),
    /// the + and move menus at the end, then the container's views.
    pub(crate) fn render_dock_ext(&mut self, id: u32, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let host = self.ensure_dock_ext_host(id, window, cx);
        let container_id = self.dock_ext_tab(id).map(|tab| tab.container.clone()).unwrap_or_default();
        let index = self.ext_host.read(cx).contributions.containers.iter().position(|container| container.id == container_id);
        let strip = h_flex()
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
            .children(index.map(|index| self.ext_place_menu(index as u16, cx)));
        let body = match (host, self.container_by_id(&container_id, cx)) {
            (Some(host), Some(container)) => self.render_container_views(&host, &container, window, cx),
            _ => div().into_any_element(),
        };
        div().size_full().flex().flex_col().bg(theme.background).child(strip).child(div().flex_1().min_h_0().child(body)).into_any_element()
    }
}

/// Close buttons of extension tabs get ids past the thread tabs' so the two never clash in one row.
const DOCK_EXT_CLOSE_ID_BASE: usize = 100_000;

#[cfg(test)]
mod tests {
    use super::{free_number, tab_title};

    #[::core::prelude::v1::test]
    fn a_second_tab_gets_the_first_free_number() {
        assert_eq!(free_number(&[]), 1);
        assert_eq!(free_number(&[1, 3]), 2);
        assert_eq!(tab_title("Claude Code", 1), "Claude Code");
        assert_eq!(tab_title("Claude Code", 2), "Claude Code 2");
    }
}
