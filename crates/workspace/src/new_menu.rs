//! The right end of the thread tabs: thread history, and ⋯ with new chats, terminals and extensions plus everything
//! the open thread can do.

use agent::thread::{ChatItem, ThreadState};
use claude_panel::ClaudePanelEvent;
use ext_host_ui::ViewContainer;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::{Side, h_flex};
use gpui_kit::*;
use hub::HubCall;

use crate::MiraiWindow;
use crate::chat_list::ChatActions as _;
use crate::keymap::{CloseFile, NewThread};
use crate::new_terminal_tab::NEW_TERMINAL_TAB;
use crate::terminal_thread_rows::tab_id;
use crate::thread_tabs::is_placeholder_tab;

const AGENT_MENU_WIDTH: Pixels = px(250.);
const HISTORY_SHOWN: usize = 30;

/// What the ⋯ menu needs from the open thread, read when the menu opens.
struct MenuThread {
    id: String,
    cwd: String,
    agent_index: usize,
    item_count: usize,
    running: bool,
    archived: bool,
    has_session_file: bool,
    context: String,
    added: usize,
    removed: usize,
    has_changes: bool,
}

fn item(label: impl Into<SharedString>, icon: &'static str) -> PopupMenuItem {
    PopupMenuItem::new(label).icon(ui::mirai_icon(icon))
}

/// Your messages and the agent's replies, for the clipboard.
fn thread_as_text(items: &[ChatItem]) -> String {
    let messages: Vec<String> = items
        .iter()
        .filter_map(|item| match item {
            ChatItem::User(text) => Some(format!("You:\n{text}")),
            ChatItem::Agent(text) | ChatItem::Cached { text, .. } => Some(format!("Agent:\n{text}")),
            _ => None,
        })
        .collect();
    messages.join("\n\n")
}

/// Each extension with a view: a pick opens a new tab of it, also when one is open already.
fn add_extension_items(menu: PopupMenu, extensions: Vec<(usize, ViewContainer)>, view: &Entity<MiraiWindow>) -> PopupMenu {
    if extensions.is_empty() {
        return menu;
    }
    extensions.into_iter().fold(menu.separator().label("Extensions"), |menu, (_, container)| {
        let view = view.clone();
        menu.item(item(container.title, "extensions").on_click(move |_, _, cx| view.update(cx, |this, cx| this.open_new_dock_ext(container.id.clone(), cx))))
    })
}

fn add_new_items(menu: PopupMenu, view: &Entity<MiraiWindow>, cx: &App) -> PopupMenu {
    let (chat_view, terminal_view, team_view) = (view.clone(), view.clone(), view.clone());
    let menu = menu
        .item(item("New thread", "new-thread").action(Box::new(NewThread)).on_click(move |_, _, cx| chat_view.update(cx, |this, cx| this.new_thread(None, cx))))
        .item(item("New terminal", "terminal").on_click(move |_, window, cx| terminal_view.update(cx, |this, cx| this.open_new_terminal_tab(window, cx))))
        .item(item("New team", "users").on_click(move |_, window, cx| team_view.update(cx, |this, cx| this.open_team_setup(window, cx))));
    add_extension_items(menu, view.read(cx).ext_containers(cx), view)
}

/// Every account that can take the thread over.
fn add_handoff_item(menu: PopupMenu, view: &Entity<MiraiWindow>, thread: &MenuThread, window: &mut Window, cx: &mut Context<PopupMenu>) -> PopupMenu {
    let accounts: Vec<(String, String, bool)> = {
        let window_state = view.read(cx);
        let hub = window_state.hub.read();
        (0..hub.pool.agent_count())
            .filter(|&index| !hub.pool.is_hidden(index))
            .map(|index| {
                let slot = hub.pool.agent(index);
                (slot.spec.id.clone(), slot.spec.display_name.clone(), index == thread.agent_index)
            })
            .collect()
    };
    let hub = view.read(cx).hub.clone();
    let (thread_id, running) = (thread.id.clone(), thread.running);
    menu.submenu_with_icon(Some(ui::mirai_icon("pull-request")), "Hand off to another model", window, cx, move |submenu, _, _| {
        accounts.iter().fold(submenu.check_side(Side::Right).scrollable(true).max_h(theme::sizes::MENU_MAX_HEIGHT), |submenu, (agent_id, name, current)| {
            let (hub, thread_id, agent_id) = (hub.clone(), thread_id.clone(), agent_id.clone());
            submenu.item(
                PopupMenuItem::new(name.clone())
                    .checked(*current)
                    .disabled(running || *current)
                    .on_click(move |_, _, _| hub.send(HubCall::ThreadMove { thread_id: thread_id.clone(), agent_id: agent_id.clone() })),
            )
        })
    })
}

/// Hand off, fork, rename, copy and continue.
fn add_thread_items(menu: PopupMenu, view: &Entity<MiraiWindow>, thread: &MenuThread, window: &mut Window, cx: &mut Context<PopupMenu>) -> PopupMenu {
    let (fork_view, rename_view, copy_view, continue_view) = (view.clone(), view.clone(), view.clone(), view.clone());
    let (fork_id, rename_id, copy_id, continue_id) = (thread.id.clone(), thread.id.clone(), thread.id.clone(), thread.id.clone());
    let last_item = thread.item_count.saturating_sub(1);
    let mut menu = add_handoff_item(menu.separator(), view, thread, window, cx)
        .item(item("Fork thread", "branch").disabled(thread.item_count == 0).on_click(move |_, window, cx| fork_view.update(cx, |this, cx| this.branch_from(fork_id.clone(), last_item, window, cx))))
        .item(item("Rename…", "file").on_click(move |_, window, cx| rename_view.update(cx, |this, cx| this.rename_thread(rename_id.clone(), window, cx))))
        .item(item("Copy as text", "attach").on_click(move |_, _, cx| {
            let text = copy_view.read(cx).hub.read().thread(&copy_id).map(|thread| thread_as_text(&thread.items)).unwrap_or_default();
            agent::sounds::play(agent::sounds::Sound::Copied);
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }));
    if thread.has_session_file {
        menu = menu.item(item("Continue in new thread", "reply").on_click(move |_, _, cx| continue_view.update(cx, |this, cx| this.continue_in_new_thread(continue_id.clone(), cx))));
    }
    menu
}

/// Details, diff, read aloud, export, and where the thread runs.
fn add_view_items(menu: PopupMenu, view: &Entity<MiraiWindow>, thread: &MenuThread, cx: &App) -> PopupMenu {
    let (info_view, diff_view) = (view.clone(), view.clone());
    let (show_info, show_changes) = (view.read(cx).show_thread_info, view.read(cx).show_changes);
    let export_hub = view.read(cx).hub.clone();
    let export_id = thread.id.clone();
    let mut menu = menu.separator().item(item("Thread details", "info").checked(show_info).on_click(move |_, _, cx| {
        info_view.update(cx, |this, cx| {
            this.show_thread_info = !this.show_thread_info;
            this.save_layout_now();
            cx.notify();
        });
    }));
    if thread.has_changes {
        menu = menu.item(item(format!("Diff +{} −{}", thread.added, thread.removed), "diff").checked(show_changes).on_click(move |_, _, cx| {
            diff_view.update(cx, |this, cx| {
                this.show_changes = !this.show_changes;
                cx.notify();
            });
        }));
    }
    if voice::is_enabled() {
        let reading = voice::thread_reads(&thread.id);
        let read_id = thread.id.clone();
        menu = menu.item(item("Read replies aloud", "volume").checked(reading).on_click(move |_, window, _| {
            voice::set_thread_reading(&read_id, !reading);
            if reading {
                voice::stop_playing();
            }
            window.refresh();
        }));
    }
    menu = menu.item(item("Export to _Memory/threads", "download").on_click(move |_, _, _| export_hub.send(HubCall::ThreadExport { thread_id: export_id.clone(), folder: None })));
    menu = menu.item(PopupMenuItem::new(format!("Host: {}", crate::short_folder_name(&thread.cwd))).disabled(true));
    if !thread.context.is_empty() {
        menu = menu.item(PopupMenuItem::new(format!("Context: {}", thread.context)).disabled(true));
    }
    menu
}

/// Archive, close and delete. A terminal thread is archived through its own store.
fn add_end_items(menu: PopupMenu, view: &Entity<MiraiWindow>, tab: Option<String>, thread: Option<&MenuThread>, cx: &App) -> PopupMenu {
    let mut menu = menu.separator();
    if let Some(thread) = thread {
        let hub = view.read(cx).hub.clone();
        let (id, archived) = (thread.id.clone(), thread.archived);
        menu = menu.item(item(if archived { "Show in list" } else { "Archive" }, "collapse").on_click(move |_, _, _| hub.send(HubCall::ThreadArchive { thread_id: id.clone(), archived: !archived })));
    } else if let Some(terminal_id) = tab.filter(|id| crate::terminal_thread_rows::raw_id(id).is_some()) {
        let archive_view = view.clone();
        menu = menu.item(item("Archive", "collapse").on_click(move |_, _, cx| archive_view.update(cx, |this, cx| this.archive_threads(vec![terminal_id.clone()], cx))));
    }
    let close_view = view.clone();
    menu = menu.item(item("Close thread", "close").action(Box::new(CloseFile)).on_click(move |_, _, cx| close_view.update(cx, |this, cx| this.close_active_thread_tab(cx))));
    if let Some(thread) = thread {
        let hub = view.read(cx).hub.clone();
        let id = thread.id.clone();
        menu = menu.item(item("Delete", "trash").on_click(move |_, _, _| {
            agent::sounds::play(agent::sounds::Sound::Deleted);
            hub.send(HubCall::ThreadDelete { thread_id: id.clone() });
        }));
    }
    menu
}

fn agent_menu(menu: PopupMenu, view: &Entity<MiraiWindow>, window: &mut Window, cx: &mut Context<PopupMenu>) -> PopupMenu {
    let tab = view.read(cx).thread_in_front();
    let thread = tab.as_deref().and_then(|id| view.read(cx).menu_thread(id));
    let mut menu = add_new_items(menu.min_w(AGENT_MENU_WIDTH).check_side(Side::Right), view, cx);
    if let Some(thread) = &thread {
        menu = add_thread_items(menu, view, thread, window, cx);
        menu = add_view_items(menu, view, thread, cx);
    }
    add_end_items(menu, view, tab, thread.as_ref(), cx)
}

fn history_menu(menu: PopupMenu, view: &Entity<MiraiWindow>, cx: &App) -> PopupMenu {
    let selected = view.read(cx).selected_thread.clone();
    let recent: Vec<(String, String)> = {
        let hub = view.read(cx).hub.read();
        hub.recent_threads()
            .into_iter()
            .filter_map(|id| hub.thread(&id).filter(|thread| !thread.archived).map(|thread| (id.clone(), thread.title.clone())))
            .take(HISTORY_SHOWN)
            .collect()
    };
    let menu = ui::picker_menu(menu);
    if recent.is_empty() {
        return menu.item(PopupMenuItem::new("No recent threads").disabled(true));
    }
    recent.into_iter().fold(menu, |menu, (id, title)| {
        let view = view.clone();
        let checked = selected.as_deref() == Some(id.as_str());
        menu.item(PopupMenuItem::new(title).checked(checked).on_click(move |_, _, cx| view.update(cx, |this, cx| this.open_thread(id.clone(), cx))))
    })
}

impl MiraiWindow {
    /// The thread tab the panel shows; none while an extension tab is in front.
    fn thread_in_front(&self) -> Option<String> {
        if self.chat_open && self.dock_ext.is_some() {
            return None;
        }
        self.selected_thread.clone().filter(|id| !is_placeholder_tab(id))
    }

    fn menu_thread(&self, thread_id: &str) -> Option<MenuThread> {
        let hub = self.hub.read();
        let thread = hub.thread(thread_id)?;
        let context = match (thread.context.used_tokens, thread.context.window_tokens) {
            (Some(used), Some(window)) if window > 0 => format!("{}k / {}k", used / 1000, window / 1000),
            (Some(used), _) => format!("{}k tokens", used / 1000),
            _ => String::new(),
        };
        Some(MenuThread {
            id: thread.id.clone(),
            cwd: thread.cwd.clone(),
            agent_index: thread.agent_index,
            item_count: thread.items.len(),
            running: thread.state == ThreadState::Running,
            archived: thread.archived,
            has_session_file: thread.session_file.is_some(),
            context,
            added: thread.changes.iter().map(|change| change.added).sum(),
            removed: thread.changes.iter().map(|change| change.removed).sum(),
            has_changes: !thread.changes.is_empty(),
        })
    }

    /// The head's buttons: thread history and ⋯. Every header of the panel ends with them.
    pub(crate) fn render_new_thread_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (history_view, menu_view) = (cx.entity(), cx.entity());
        h_flex()
            .flex_none()
            .gap(px(2.))
            .items_center()
            .child(
                ui::kit::shell::icon_button::icon_button("thread-history", "clock", false, cx)
                    .tooltip("Thread history")
                    .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, cx| history_menu(menu, &history_view, cx)),
            )
            .child(
                ui::kit::shell::icon_button::icon_button("thread-menu", "more", false, cx)
                    .tooltip("More")
                    .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, window, cx| agent_menu(menu, &menu_view, window, cx)),
            )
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
