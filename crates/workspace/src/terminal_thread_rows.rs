//! Terminal threads in the sidebar and tabs: a cached copy of the stored list, so no frame reads the file.
//! Their ids in the sidebar, tabs and `selected_thread` are the stored id with a `tt:` prefix.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use claude_panel::terminal_threads::{self, TerminalThread};
use claude_panel::transcript::log_file_for;
use hub::HubCall;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::component::WindowExt as _;
use gpui_kit::*;

use crate::{MiraiWindow, NoticeExt as _};

const ID_PREFIX: &str = "tt:";
const WATCH_INTERVAL: Duration = Duration::from_secs(3);

/// The stored id inside a sidebar or tab id; None for ordinary hub thread ids.
pub(crate) fn raw_id(thread_id: &str) -> Option<&str> {
    thread_id.strip_prefix(ID_PREFIX)
}

pub(crate) fn tab_id(raw_id: &str) -> String {
    format!("{ID_PREFIX}{raw_id}")
}

fn file_modified() -> Option<SystemTime> {
    std::fs::metadata(paths::mirai_dir().join("terminal_threads.json")).and_then(|metadata| metadata.modified()).ok()
}

pub(crate) struct TerminalThreadList {
    threads: Vec<TerminalThread>,
    modified: Option<SystemTime>,
}

impl TerminalThreadList {
    pub(crate) fn load() -> Self {
        Self { threads: terminal_threads::load(), modified: file_modified() }
    }

    /// Looks up by sidebar id (`tt:` + stored id).
    pub(crate) fn find(&self, thread_id: &str) -> Option<&TerminalThread> {
        let raw = raw_id(thread_id)?;
        self.threads.iter().find(|thread| thread.id == raw)
    }

    /// Adds a thread just made in memory, before the background save reaches the file.
    pub(crate) fn add(&mut self, thread: TerminalThread) {
        if !self.threads.iter().any(|existing| existing.id == thread.id) {
            self.threads.push(thread);
        }
    }

    /// Not archived and without a found log file yet.
    fn without_log(&self, known: &HashMap<String, PathBuf>) -> Vec<TerminalThread> {
        self.threads.iter().filter(|thread| !thread.archived && !known.contains_key(&thread.id)).cloned().collect()
    }

    pub(crate) fn is_alive(&self, thread_id: &str) -> bool {
        self.find(thread_id).is_some_and(|thread| !thread.archived)
    }

    /// Not archived, in this project folder, with a title matching the search.
    pub(crate) fn in_folder(&self, folder: &str, search: &str) -> Vec<&TerminalThread> {
        let search = search.to_lowercase();
        self.threads
            .iter()
            .filter(|thread| !thread.archived && agent::projects::same_folder(&thread.folder, folder))
            .filter(|thread| search.is_empty() || thread.title.to_lowercase().contains(&search))
            .collect()
    }
}

impl MiraiWindow {
    /// Picks up changes made from the terminal panel (new sessions, new titles) without waiting for a click,
    /// and looks for the CLI log files of threads that have none yet.
    pub(crate) fn start_terminal_thread_watch(&self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(WATCH_INTERVAL).await;
            let Ok((known_modified, without_log)) = this.update(cx, |this, _| (this.terminal_threads.modified, this.terminal_threads.without_log(&this.terminal_page.log_files))) else {
                break;
            };
            let (reloaded, found) = cx
                .background_spawn(async move {
                    let reloaded = (file_modified() != known_modified).then(TerminalThreadList::load);
                    (reloaded, find_log_files(&without_log))
                })
                .await;
            if reloaded.is_none() && found.is_empty() {
                continue;
            }
            let updated = this.update(cx, |this, cx| {
                if let Some(list) = reloaded {
                    this.terminal_threads = list;
                }
                this.terminal_page.log_files.extend(found);
                cx.notify();
            });
            if updated.is_err() {
                break;
            }
        })
        .detach();
    }

    /// A new chat thread that starts by reading the CLI's log file of this terminal thread.
    fn continue_terminal_thread_as_chat(&mut self, thread_id: &str, cx: &mut Context<Self>) {
        let Some(thread) = self.terminal_threads.find(thread_id).cloned() else { return };
        let Some(log_file) = self.terminal_page.log_files.get(&thread.id) else { return };
        let call = HubCall::ThreadFromFile { project_folder: thread.folder, agent_index: None, title: format!("{} (chat)", thread.title), file_path: log_file.to_string_lossy().into_owned() };
        let hub = self.hub.clone();
        cx.spawn(async move |this, cx| {
            let Ok(answer) = hub.call(call).await else { return };
            let Some(new_thread_id) = answer.get("threadId").and_then(|id| id.as_str()).map(String::from) else {
                hub.read_notice(answer.get("error").and_then(|error| error.as_str()).unwrap_or("could not open a chat thread").to_string());
                return;
            };
            let _ = this.update(cx, |this, cx| this.open_thread(new_thread_id, cx));
        })
        .detach();
    }

    pub(crate) fn archive_terminal_thread(&mut self, thread_id: &str, cx: &mut Context<Self>) {
        if let Some(raw) = raw_id(thread_id).map(String::from) {
            self.change_stored_thread(move || terminal_threads::set_archived(&raw, true), cx);
        }
        self.close_thread_tab(thread_id, cx);
        cx.notify();
    }

    pub(crate) fn delete_terminal_threads(&mut self, thread_ids: &[String], cx: &mut Context<Self>) {
        let raw_ids: Vec<String> = thread_ids.iter().filter_map(|id| raw_id(id)).map(String::from).collect();
        if raw_ids.is_empty() {
            return;
        }
        for thread_id in thread_ids {
            self.close_thread_tab(thread_id, cx);
        }
        self.change_stored_thread(move || terminal_threads::remove(&raw_ids), cx);
    }

    /// Runs the file change off the UI thread, then reloads the list.
    fn change_stored_thread(&self, change: impl FnOnce() + Send + 'static, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_spawn(async move { change() }).await;
            let list = cx.background_spawn(async { TerminalThreadList::load() }).await;
            let _ = this.update(cx, |this, cx| {
                this.terminal_threads = list;
                cx.notify();
            });
        })
        .detach();
    }

    fn rename_terminal_thread(&mut self, thread_id: String, window: &mut Window, cx: &mut Context<Self>) {
        let title = self.terminal_threads.find(&thread_id).map(|thread| thread.title.clone()).unwrap_or_default();
        let input = cx.new(|cx| InputState::new(window, cx).default_value(title));
        let view = cx.entity();
        window.open_dialog(cx, move |dialog, _, _| {
            let (input_for_ok, view, thread_id) = (input.clone(), view.clone(), thread_id.clone());
            dialog.title("Rename thread").child(Input::new(&input)).footer(crate::dialogs::footer("Rename")).on_ok(move |_, _, cx| {
                let title = input_for_ok.read(cx).value().trim().to_string();
                if let (false, Some(raw)) = (title.is_empty(), raw_id(&thread_id).map(String::from)) {
                    view.update(cx, |this, cx| this.change_stored_thread(move || terminal_threads::rename(&raw, &title), cx));
                }
                true
            })
        });
    }
}

fn find_log_files(threads: &[TerminalThread]) -> Vec<(String, PathBuf)> {
    threads.iter().filter_map(|thread| log_file_for(thread).map(|path| (thread.id.clone(), path))).collect()
}

/// Right-click menu of a terminal thread row. "Continue as chat thread" only when the CLI's log file was found.
pub(crate) fn terminal_thread_menu(menu: PopupMenu, view: &Entity<MiraiWindow>, clicked: &str, has_log_file: bool) -> PopupMenu {
    let (open_view, continue_view, rename_view, archive_view) = (view.clone(), view.clone(), view.clone(), view.clone());
    let (open_id, continue_id, rename_id, archive_id) = (clicked.to_string(), clicked.to_string(), clicked.to_string(), clicked.to_string());
    let (select_view, select_id, delete_view, delete_id) = (view.clone(), clicked.to_string(), view.clone(), clicked.to_string());
    let menu = menu
        .item(PopupMenuItem::new("Select").on_click(move |_, _, cx| select_view.update(cx, |this, cx| this.enter_select_mode(Some(select_id.clone()), cx))))
        .item(PopupMenuItem::new("Open").on_click(move |_, _, cx| open_view.update(cx, |this, cx| this.open_thread(open_id.clone(), cx))));
    let menu = if has_log_file {
        menu.item(PopupMenuItem::new("Continue as chat thread").on_click(move |_, _, cx| continue_view.update(cx, |this, cx| this.continue_terminal_thread_as_chat(&continue_id, cx))))
    } else {
        menu
    };
    menu.item(PopupMenuItem::new("Rename…").on_click(move |_, window, cx| rename_view.update(cx, |this, cx| this.rename_terminal_thread(rename_id.clone(), window, cx))))
        .separator()
        .item(PopupMenuItem::new("Archive").on_click(move |_, _, cx| archive_view.update(cx, |this, cx| this.archive_terminal_thread(&archive_id, cx))))
        .item(PopupMenuItem::new("Delete…").on_click(move |_, window, cx| delete_view.update(cx, |this, cx| this.confirm_delete_threads(vec![delete_id.clone()], window, cx))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn ids_round_trip_and_hub_ids_have_no_raw_id() {
        assert_eq!(raw_id(&tab_id("abc")), Some("abc"));
        assert_eq!(raw_id("hub-thread-1"), None);
    }
}
