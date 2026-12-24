//! The middle tab bar (the page, then one tab per open file) and the project panel's place in the window.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::theme::Theme;
use hub::{HubCall, ProjectCall};
use project_panel::ProjectPanel;
use gpui_kit::component::dialog::{DialogAction, DialogClose, DialogFooter};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, WindowExt as _};
use gpui_kit::*;
use std::path::PathBuf;

use crate::dock_tabs::DockPane;
use crate::keymap::{CloseFile, ReopenClosedTab, SaveFile, ToggleProjectPanel};
use crate::{MiraiWindow, NoticeExt as _, Page};

impl MiraiWindow {
    pub(crate) fn showing_file(&self, cx: &App) -> bool {
        self.page == Page::Thread && !self.project_focus.editor_blank && self.dock.shows(DockPane::Explorer) && !self.git_diffs.is_showing() && self.editor_pane.read(cx).has_files()
    }

    pub(crate) fn open_file(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.git_diffs.hide();
        self.project_focus.editor_blank = false;
        crate::file_finder::remember_recent(&path);
        self.refresh_git_branch();
        let opened = self.editor_pane.update(cx, |pane, cx| pane.open(path.clone(), window, cx));
        match opened {
            Ok(()) => {
                self.open_dock_pane(DockPane::Explorer, cx);
                self.pull_on_open(&path, window, cx);
            }
            Err(message) => self.hub.read_notice(message),
        }
        self.start_auto_save(window, cx);
        cx.notify();
    }

    pub(crate) fn on_reopen_closed_tab(&mut self, _: &ReopenClosedTab, window: &mut Window, cx: &mut Context<Self>) {
        if !self.editor_pane.update(cx, |pane, cx| pane.reopen_closed(window, cx)) {
            self.hub.read_notice("No closed tab to reopen".to_string());
            return;
        }
        self.project_focus.editor_blank = false;
        self.open_dock_pane(DockPane::Explorer, cx);
        cx.notify();
    }

    fn show_file_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let previous = self.editor_pane.read(cx).active_index();
        let was_diff = self.git_diffs.is_showing();
        self.git_diffs.hide();
        self.project_focus.editor_blank = false;
        if previous != index && !was_diff {
            self.auto_save_on_tab_leave(previous, window, cx);
        }
        self.editor_pane.update(cx, |pane, cx| pane.set_active(index, window, cx));
        cx.notify();
    }

    /// An unsaved file asks first: Save, Don't save or Cancel.
    fn close_file_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let unsaved_path = self.editor_pane.read(cx).files().get(index).filter(|file| file.is_dirty()).map(|file| file.path().to_path_buf());
        match unsaved_path {
            Some(path) => self.ask_before_closing(index, path, window, cx),
            None => self.close_file_tab_now(index, window, cx),
        }
    }

    fn ask_before_closing(&mut self, index: usize, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.entity().downgrade();
        let file_name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        agent::sounds::play(agent::sounds::Sound::DialogOpen);
        window.open_dialog(cx, move |dialog, _, cx| {
            let (view_for_save, view_for_discard) = (view.clone(), view.clone());
            dialog
                .title(format!("Save changes to {file_name}?"))
                .child(div().text_sm().text_color(cx.theme().muted_foreground).child("Your changes are lost if you don't save them."))
                .footer(
                    DialogFooter::new()
                        .child(DialogClose::new().child(Button::new("close-file-cancel").label("Cancel").outline()))
                        .child(Button::new("close-file-discard").label("Don't save").outline().on_click(move |_, window, cx| {
                            window.close_dialog(cx);
                            let _ = view_for_discard.update(cx, |this, cx| this.close_file_tab_now(index, window, cx));
                        }))
                        .child(DialogAction::new().child(Button::new("close-file-save").label("Save").primary())),
                )
                .on_ok(move |_, window, cx| {
                    let _ = view_for_save.update(cx, |this, cx| this.save_and_close_file_tab(index, window, cx));
                    true
                })
        });
    }

    fn save_and_close_file_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let saved = self.editor_pane.update(cx, |pane, cx| {
            pane.set_active(index, window, cx);
            pane.save_active(window, cx)
        });
        match saved {
            Ok(_) => self.close_file_tab_now(index, window, cx),
            Err(message) => self.hub.read_notice(message),
        }
    }

    fn close_file_tab_now(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        agent::sounds::play(agent::sounds::Sound::Deleted);
        self.editor_pane.update(cx, |pane, cx| pane.close(index, cx));
        if self.editor_pane.read(cx).files().is_empty() {
            window.focus(&self.focus_handle, cx);
        }
        cx.notify();
    }

    pub(crate) fn on_save_file(&mut self, _: &SaveFile, window: &mut Window, cx: &mut Context<Self>) {
        if !self.showing_file(cx) {
            return;
        }
        match self.editor_pane.update(cx, |pane, cx| pane.save_active(window, cx)) {
            Ok(Some(saved)) => {
                play_first_save_sound();
                self.record_local_history(saved.clone(), cx);
                let project_folder = self.project_root.clone();
                self.index_project(&project_folder, cx);
                self.upload_after_save(saved, window, cx);
            }
            Ok(None) => {}
            Err(message) => self.hub.read_notice(message),
        }
        self.refresh_git_branch();
        self.search_panel.update(cx, |panel, cx| panel.refresh(cx));
        cx.notify();
    }

    pub(crate) fn on_close_file(&mut self, _: &CloseFile, window: &mut Window, cx: &mut Context<Self>) {
        if self.dock.shows(DockPane::Explorer) && self.git_diffs.is_showing() {
            self.close_active_git_diff(cx);
        } else if self.showing_file(cx) {
            let active = self.editor_pane.read(cx).active_index();
            self.close_file_tab(active, window, cx);
        } else if self.page == Page::Thread {
            self.close_active_thread_tab(cx);
        }
    }

    pub(crate) fn on_toggle_project_panel(&mut self, _: &ToggleProjectPanel, _: &mut Window, cx: &mut Context<Self>) {
        self.toggle_project_panel(cx);
    }

    /// Ctrl+Shift+E: the Explorer side bar view, hidden again when it is already shown.
    pub(crate) fn toggle_project_panel(&mut self, cx: &mut Context<Self>) {
        self.toggle_side_view(crate::layout_regions::SideView::Explorer, cx);
    }

    /// The one way to switch project: new threads open there, and a fresh thread tab in it becomes active.
    /// Title bar, sidebar, context strip, git panel and rules all follow the active thread's folder (`project_root`).
    pub(crate) fn set_active_project(&mut self, folder: String, cx: &mut Context<Self>) {
        self.hub.send(HubCall::Project(ProjectCall::Select { folder: folder.clone() }));
        self.new_thread(Some(folder), cx);
    }

    /// The panel follows the open thread's folder, else the folder new threads open in.
    /// Only the cheap folder check stays in render; the root switch runs once on the next frame.
    pub(crate) fn sync_project_root(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let folder = {
            let hub = self.hub.read();
            let chat_folder = self.selected_thread.as_deref().and_then(|thread_id| hub.thread(thread_id)).map(|thread| thread.cwd.clone());
            let terminal_folder = self.selected_thread.as_deref().and_then(|thread_id| self.terminal_threads.find(thread_id)).map(|thread| thread.folder.clone());
            chat_folder.or(terminal_folder).filter(|folder| !folder.is_empty()).unwrap_or_else(|| hub.working_folder.clone())
        };
        for panel in self.all_terminal_panels() {
            panel.update(cx, |panel, _| panel.set_active_folder(folder.clone()));
        }
        if folder == self.project_root {
            self.project_focus.root_switch_pending = None;
            return;
        }
        if self.project_focus.root_switch_pending.as_deref() == Some(folder.as_str()) {
            return;
        }
        self.project_focus.root_switch_pending = Some(folder.clone());
        let view = cx.entity();
        window.defer(cx, move |window, cx| {
            let _ = view.update(cx, |this, cx| this.apply_project_root(folder, window, cx));
        });
    }

    fn apply_project_root(&mut self, folder: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.project_focus.root_switch_pending.as_deref() != Some(folder.as_str()) {
            return;
        }
        self.project_focus.root_switch_pending = None;
        if folder == self.project_root {
            return;
        }
        self.leave_project(cx);
        self.git_branch = crate::editor_status::read_git_branch(std::path::Path::new(&folder));
        self.project_panel.update(cx, |panel, cx| panel.set_root(PathBuf::from(&folder), cx));
        self.git_panel.update(cx, |panel, cx| panel.set_root(PathBuf::from(&folder), cx));
        self.git_graph.update(cx, |graph, cx| graph.set_root(PathBuf::from(&folder), cx));
        self.brain_view.update(cx, |brain, cx| brain.set_root(PathBuf::from(&folder), cx));
        self.search_panel.update(cx, |panel, cx| panel.set_root(PathBuf::from(&folder), cx));
        self.editor_pane.update(cx, |pane, _| pane.set_project_root(PathBuf::from(&folder)));
        self.index_project(&folder, cx);
        self.show_workspace_of(&folder);
        self.project_root = folder;
        self.enter_project(window, cx);
        cx.notify();
    }

    /// The sidebar follows the open project: a thread from another workspace shows that workspace.
    fn show_workspace_of(&self, folder: &str) {
        let other_workspace = {
            let hub = self.hub.read();
            if hub.in_shown_workspace(folder) { None } else { hub.workspace_of(folder) }
        };
        if let Some(name) = other_workspace {
            self.hub.send(HubCall::Project(ProjectCall::Workspace { action: "show".into(), name, new_name: String::new(), folder: String::new() }));
        }
    }

    pub(crate) fn show_editor_notice(&mut self, cx: &mut Context<Self>) {
        if let Some(note) = self.editor_pane.update(cx, |pane, _| pane.take_notice()) {
            self.hub.read_notice(note);
        }
    }

    pub(crate) fn render_middle_area(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.middle(window, cx)
    }

    /// The open project's files as tabs above the editor. The file in front always shows, even from another folder.
    pub(crate) fn render_file_strip(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let showing_file = self.showing_file(cx);
        let blank = self.project_focus.editor_blank;
        let pane = self.editor_pane.read(cx);
        let active_file = pane.active_index();
        let shown: Vec<bool> = pane.files().iter().enumerate().map(|(index, file)| (!blank && index == active_file) || self.path_in_open_project(file.path())).collect();
        let paths: Vec<&std::path::Path> = pane.files().iter().map(|file| file.path()).collect();
        let labels = tab_labels(&paths);
        let files: Vec<(String, bool, bool, bool)> = pane.files().iter().zip(labels).map(|(file, label)| (label, file.is_dirty(), file.is_preview(), file.is_pinned())).collect();
        let file_tabs: Vec<AnyElement> = files
            .into_iter()
            .enumerate()
            .filter(|(index, _)| shown.get(*index).copied().unwrap_or(true))
            .map(|(index, (name, dirty, preview, pinned))| self.render_file_tab(index, name, (dirty, preview, pinned), showing_file && index == active_file, cx).into_any_element())
            .collect();
        let diff_tabs = self.render_git_diff_tabs(cx);
        let tabs = ui::kit::shell::tabs::tab_strip_row("file-tabs").children(file_tabs).children(diff_tabs);
        ui::kit::shell::tabs::tab_bar(tabs, Some(self.render_editor_menu(cx).into_any_element()), cx)
    }

    fn render_file_tab(&mut self, index: usize, name: String, (dirty, preview, pinned): (bool, bool, bool), active: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let group = SharedString::from(format!("file-tab-{index}"));
        let view = cx.entity();
        let panel = self.project_panel.clone();
        let path = self.editor_pane.read(cx).files().get(index).map(|file| file.path().to_path_buf()).unwrap_or_default();
        ui::draggable_tab(tab_shell(SharedString::from(format!("file-tab-{index}")), active, &theme), "file-tabs", index, name.clone())
            .on_drop(cx.listener(move |this, dragged: &ui::DraggedTab, _, cx| {
                if dragged.strip == "file-tabs" {
                    this.editor_pane.update(cx, |pane, cx| pane.move_tab(dragged.index, index, cx));
                }
            }))
            .group(group.clone())
            .child(ui::kit::shell::tabs::tab_label(name, preview))
            .child(close_slot(index, (dirty, pinned), active, group, &theme, cx))
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                if event.click_count() >= 2 {
                    this.editor_pane.update(cx, |pane, cx| pane.keep_open(index, cx));
                }
                this.show_file_tab(index, window, cx)
            }))
            .on_mouse_up(MouseButton::Middle, cx.listener(move |this, _, window, cx| this.close_file_tab(index, window, cx)))
            .context_menu(move |popup, _, cx| {
                let popup = tab_close_items(popup, &view, index, pinned);
                ProjectPanel::file_menu(popup.separator(), &panel, path.clone(), cx)
            })
    }

    /// The editor's ⋯ menu (like VS Code's): word wrap, whitespace, tab size, preview tabs, collapse folders.
    fn render_editor_menu(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity();
        let pane = self.editor_pane.read(cx);
        let (wrap, whitespace, tab_size, preview) = (pane.soft_wrap(), pane.show_whitespace(), pane.tab_size(), pane.preview_tabs());
        let outline_on = self.outline_is_open();
        let minimap = pane.minimap_visible();
        let active_path = pane.active_file_path().map(|path| path.to_path_buf());
        let is_split = pane.is_split();
        let (can_side_preview, side_preview_on, has_closed) = (pane.can_side_preview(), pane.side_preview_on(), pane.has_closed_tabs());
        let server_path = active_path.filter(|path| crate::editor_header::is_linked_to_server(path));
        Button::new("editor-menu").ghost().with_size(ui::ICON_BUTTON).icon(ui::mirai_icon("more")).tooltip("Editor options").dropdown_menu(move |menu, window, cx| {
            let toggle = |label: &'static str, checked: bool, action: fn(&mut MiraiWindow, bool, &mut Window, &mut Context<MiraiWindow>)| {
                let view = view.clone();
                PopupMenuItem::new(label).checked(checked).on_click(move |_, window, cx| view.update(cx, |this, cx| action(this, !checked, window, cx)))
            };
            let tab_view = view.clone();
            let weak_view = view.downgrade();
            let history_view = view.clone();
            let menu = menu
                .item(PopupMenuItem::new("Local history\u{2026}").on_click(move |_, window, cx| history_view.update(cx, |this, cx| this.open_local_history(window, cx))))
                .item(MiraiWindow::go_to_file_item(&weak_view));
            let menu = MiraiWindow::split_menu_items(menu, &view, is_split);
            let menu = if can_side_preview {
                let side_view = view.clone();
                menu.item(PopupMenuItem::new("Preview to the side").checked(side_preview_on).on_click(move |_, _, cx| side_view.update(cx, |this, cx| this.editor_pane.update(cx, |pane, cx| pane.toggle_side_preview(cx)))))
            } else {
                menu
            };
            let menu = if has_closed {
                let reopen_view = view.clone();
                menu.item(PopupMenuItem::new("Reopen closed tab").on_click(move |_, window, cx| reopen_view.update(cx, |this, cx| this.on_reopen_closed_tab(&ReopenClosedTab, window, cx))))
            } else {
                menu
            };
            let menu = menu.separator();
            let menu = menu.item(toggle("Word wrap", wrap, |this, on, window, cx| this.set_editor_wrap(on, window, cx)))
                .item(toggle("Show whitespace", whitespace, |this, on, window, cx| this.set_editor_whitespace(on, window, cx)))
                .item(toggle("Minimap", minimap, |this, on, _, cx| this.set_editor_minimap(on, cx)))
                .item(toggle("Outline", outline_on, |this, _, window, cx| this.on_toggle_outline(&crate::keymap::ToggleOutline, window, cx)))
                .item(toggle("Preview tabs", preview, |this, on, _, cx| this.set_editor_preview_tabs(on, cx)))
                .submenu(format!("Tab size · {tab_size}"), window, cx, move |mut submenu, _, _| {
                    for size in [2, 4, 8] {
                        let view = tab_view.clone();
                        submenu = submenu.item(PopupMenuItem::new(size.to_string()).checked(size == tab_size).on_click(move |_, _, cx| view.update(cx, |this, cx| this.set_editor_tab_size(size, cx))));
                    }
                    submenu
                })
                .separator()
                .item(toggle("Collapse all folders", false, |this, _, _, cx| this.project_panel.update(cx, |panel, cx| panel.collapse_all(cx))));
            match &server_path {
                Some(path) => crate::editor_header::server_menu_items(menu, &weak_view, path),
                None => menu,
            }
        })
    }

    fn save_editor_preferences(change: impl FnOnce(&mut agent::store::Preferences)) {
        let mut preferences = agent::store::load_preferences();
        change(&mut preferences);
        agent::store::save_preferences(&preferences);
    }

    fn set_editor_wrap(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        Self::save_editor_preferences(|preferences| preferences.editor_no_wrap = !on);
        self.editor_pane.update(cx, |pane, cx| pane.set_soft_wrap(on, window, cx));
    }

    fn set_editor_whitespace(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        Self::save_editor_preferences(|preferences| preferences.editor_show_whitespace = on);
        self.editor_pane.update(cx, |pane, cx| pane.set_show_whitespace(on, window, cx));
    }

    fn set_editor_preview_tabs(&mut self, on: bool, cx: &mut Context<Self>) {
        Self::save_editor_preferences(|preferences| preferences.editor_preview_tabs_off = !on);
        self.editor_pane.update(cx, |pane, cx| pane.set_preview_tabs(on, cx));
    }

    fn set_editor_tab_size(&mut self, size: usize, cx: &mut Context<Self>) {
        Self::save_editor_preferences(|preferences| preferences.editor_tab_size = size);
        self.editor_pane.update(cx, |pane, cx| pane.set_tab_size(size, cx));
    }

    fn close_other_file_tabs(&mut self, keep: usize, cx: &mut Context<Self>) {
        let count = self.editor_pane.read(cx).files().len();
        for index in (keep + 1..count).rev().chain((0..keep).rev()) {
            self.close_file_tab_if_saved(index, cx);
        }
        self.git_diffs.close_all();
        self.after_bulk_close(cx);
    }

    fn close_file_tabs_to_right(&mut self, keep: usize, cx: &mut Context<Self>) {
        let count = self.editor_pane.read(cx).files().len();
        for index in (keep + 1..count).rev() {
            self.close_file_tab_if_saved(index, cx);
        }
        self.after_bulk_close(cx);
    }

    fn close_saved_file_tabs(&mut self, cx: &mut Context<Self>) {
        self.close_all_file_tabs(cx);
    }

    fn toggle_file_tab_pin(&mut self, index: usize, cx: &mut Context<Self>) {
        self.editor_pane.update(cx, |pane, cx| pane.toggle_pin(index, cx));
        cx.notify();
    }

    /// Unsaved and pinned files stay open; a notice says how many are unsaved.
    pub(crate) fn close_all_file_tabs(&mut self, cx: &mut Context<Self>) {
        let count = self.editor_pane.read(cx).files().len();
        for index in (0..count).rev() {
            self.close_file_tab_if_saved(index, cx);
        }
        self.after_bulk_close(cx);
    }

    fn close_file_tab_if_saved(&mut self, index: usize, cx: &mut Context<Self>) {
        let keep = self.editor_pane.read(cx).files().get(index).is_some_and(|file| file.is_dirty() || file.is_pinned());
        if !keep {
            self.editor_pane.update(cx, |pane, cx| pane.close(index, cx));
        }
    }

    /// "File history" from a tab or the file tree: the Git view's History tab with only this file's commits.
    pub(crate) fn show_file_history(&mut self, path: std::path::PathBuf, cx: &mut Context<Self>) {
        self.show_side_view(crate::layout_regions::SideView::Git, cx);
        self.git_panel.update(cx, |panel, cx| panel.show_file_history(path, cx));
    }

    fn after_bulk_close(&mut self, cx: &mut Context<Self>) {
        let unsaved_count = self.editor_pane.read(cx).files().iter().filter(|file| file.is_dirty()).count();
        if unsaved_count > 0 {
            self.hub.read_notice(format!("{unsaved_count} unsaved file(s) left open"));
        }
        cx.notify();
    }
}

fn tab_close_items(popup: PopupMenu, view: &Entity<MiraiWindow>, index: usize, pinned: bool) -> PopupMenu {
    let (close, others, right, saved, all, pin) = (view.clone(), view.clone(), view.clone(), view.clone(), view.clone(), view.clone());
    let history = view.clone();
    let pin_label = if pinned { "Unpin tab" } else { "Pin tab" };
    popup
        .item(PopupMenuItem::new("Close").on_click(move |_, window, cx| close.update(cx, |this, cx| this.close_file_tab(index, window, cx))))
        .item(PopupMenuItem::new("Close others").on_click(move |_, _, cx| others.update(cx, |this, cx| this.close_other_file_tabs(index, cx))))
        .item(PopupMenuItem::new("Close to the right").on_click(move |_, _, cx| right.update(cx, |this, cx| this.close_file_tabs_to_right(index, cx))))
        .item(PopupMenuItem::new("Close saved").on_click(move |_, _, cx| saved.update(cx, |this, cx| this.close_saved_file_tabs(cx))))
        .item(PopupMenuItem::new("Close all").on_click(move |_, _, cx| all.update(cx, |this, cx| this.close_all_tabs(cx))))
        .separator()
        .item(PopupMenuItem::new(pin_label).on_click(move |_, _, cx| pin.update(cx, |this, cx| this.toggle_file_tab_pin(index, cx))))
        .item(PopupMenuItem::new("File history").on_click(move |_, _, cx| {
            history.update(cx, |this, cx| {
                let path = this.editor_pane.read(cx).files().get(index).map(|file| file.path().to_path_buf());
                if let Some(path) = path {
                    this.show_file_history(path, cx);
                }
            })
        }))
}

/// Tab names: the file name, plus its folder when two open files share a name.
fn tab_labels(paths: &[&std::path::Path]) -> Vec<String> {
    let name_of = |path: &std::path::Path| path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let names: Vec<String> = paths.iter().map(|path| name_of(path)).collect();
    paths
        .iter()
        .zip(&names)
        .map(|(path, name)| {
            let shared = names.iter().filter(|other| *other == name).count() > 1;
            let folder = path.parent().map(name_of).filter(|folder| !folder.is_empty());
            match (shared, folder) {
                (true, Some(folder)) => format!("{name} · {folder}"),
                _ => name.clone(),
            }
        })
        .collect()
}

pub(crate) use ui::kit::shell::tabs::tab_shell;

fn close_slot(index: usize, (dirty, pinned): (bool, bool), active: bool, group: SharedString, theme: &Theme, cx: &mut Context<MiraiWindow>) -> AnyElement {
    let view = cx.entity();
    let on_close = Box::new(move |window: &mut Window, cx: &mut App| view.update(cx, |this, cx| this.close_file_tab(index, window, cx)));
    ui::kit::shell::tabs::file_tab_close_slot(index, dirty, pinned, active, group, theme, on_close)
}

pub(crate) fn page_label(page: Page) -> &'static str {
    match page {
        Page::Thread => "Thread",
        Page::Usage => "Usage",
        Page::Database => "Database",
        Page::Todo => "Todo",
        Page::Extensions => "Extensions",
        Page::Git => "Git",
        Page::Brain => "Brain",
        Page::Settings(_) => "Settings",
        Page::ExtPanel(_) => "Extension",
    }
}

fn play_first_save_sound() {
    static PLAYED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !PLAYED.swap(true, std::sync::atomic::Ordering::Relaxed) {
        agent::sounds::play(agent::sounds::Sound::FirstSave);
    }
}
