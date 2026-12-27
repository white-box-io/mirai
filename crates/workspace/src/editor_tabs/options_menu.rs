//! The ⋯ button of the tab row: everything for the shown file, the editor's settings and the editor area.

use std::path::PathBuf;

use editor_pane::EditorPane;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::*;
use project_panel::ProjectPanel;

use crate::MiraiWindow;
use crate::dock_tabs::DockPane;
use crate::keymap::{DeployChanges, FormatDocument, ReopenClosedTab, SaveFile, ToggleOutline};

type Toggle = fn(&mut MiraiWindow, bool, &mut Window, &mut Context<MiraiWindow>);

/// What the menu needs to know about the file in front.
struct ShownFile {
    pane: Entity<EditorPane>,
    path: PathBuf,
    location: String,
    dirty: bool,
    markdown_rendered: Option<bool>,
    side_preview: Option<bool>,
    server_state: Option<String>,
}

fn action_item(view: &Entity<MiraiWindow>, label: &'static str, action: fn(&mut MiraiWindow, &mut Window, &mut Context<MiraiWindow>)) -> PopupMenuItem {
    let view = view.clone();
    PopupMenuItem::new(label).on_click(move |_, window, cx| view.update(cx, |this, cx| action(this, window, cx)))
}

fn toggle_item(view: &Entity<MiraiWindow>, label: &'static str, checked: bool, action: Toggle) -> PopupMenuItem {
    let view = view.clone();
    PopupMenuItem::new(label).checked(checked).on_click(move |_, window, cx| view.update(cx, |this, cx| action(this, !checked, window, cx)))
}

/// Where the file is, then what can be done with this one file.
fn file_items(menu: PopupMenu, view: &Entity<MiraiWindow>, file: &ShownFile, panel: &Entity<ProjectPanel>, window: &mut Window, cx: &mut Context<PopupMenu>) -> PopupMenu {
    let (copied, revealed) = (file.path.clone(), file.path.clone());
    let pane = file.pane.clone();
    let actions_path = file.path.clone();
    let actions_panel = panel.clone();
    let mut menu = menu
        .item(PopupMenuItem::new(file.location.clone()).disabled(true))
        .item(PopupMenuItem::new("Copy path").on_click(move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(copied.display().to_string()))))
        .item(PopupMenuItem::new("Reveal in File Explorer").on_click(move |_, _, cx| cx.reveal_path(&revealed)))
        .submenu("Files in this folder", window, cx, move |submenu, window, cx| editor_pane::folder_files_menu(submenu, &pane, window, cx))
        .submenu("File actions", window, cx, move |submenu, _, cx| ProjectPanel::file_menu(submenu, &actions_panel, actions_path.clone(), cx))
        .separator()
        .item(action_item(view, "Save", |this, window, cx| this.on_save_file(&SaveFile, window, cx)).disabled(!file.dirty))
        .item(action_item(view, "Format document", |this, window, cx| this.on_format_document(&FormatDocument, window, cx)));
    if let Some(rendered) = file.markdown_rendered {
        menu = menu.item(toggle_item(view, "Preview", rendered, |this, _, _, cx| this.editor_pane.update(cx, |pane, cx| pane.toggle_markdown_view(cx))));
    }
    if let Some(on) = file.side_preview {
        menu = menu.item(toggle_item(view, "Preview to the side", on, |this, _, _, cx| this.editor_pane.update(cx, |pane, cx| pane.toggle_side_preview(cx))));
    }
    menu.separator()
}

fn area_items(menu: PopupMenu, view: &Entity<MiraiWindow>, has_browsers: bool, maximized: bool) -> PopupMenu {
    let menu = menu
        .separator()
        .item(action_item(view, "New browser tab", |this, _, cx| this.add_dock_pane(DockPane::Browser, cx)))
        .item(action_item(view, "New terminal", |this, _, cx| this.add_dock_pane(DockPane::Terminal, cx)));
    let menu = if has_browsers { menu.item(action_item(view, "Close all browser tabs", |this, _, cx| this.close_all_browser_tabs(cx))) } else { menu };
    menu.item(toggle_item(view, "Maximize the editor area", maximized, |this, _, _, cx| this.toggle_dock_maximized(cx)))
}

impl MiraiWindow {
    fn shown_file(&mut self, cx: &mut Context<Self>) -> Option<ShownFile> {
        let location = self.editor_pane.update(cx, |pane, cx| pane.location_label(cx))?;
        let pane = self.editor_pane.read(cx);
        let path = pane.active_file_path()?.to_path_buf();
        let dirty = pane.files().get(pane.active_index()).is_some_and(|file| file.is_dirty());
        let markdown_rendered = pane.markdown_rendered();
        let side_preview = pane.can_side_preview().then(|| pane.side_preview_on());
        let server_state = crate::editor_header::is_linked_to_server(&path).then(|| self.server_state_text(&path, cx));
        Some(ShownFile { pane: self.editor_pane.clone(), path, location, dirty, markdown_rendered, side_preview, server_state })
    }

    pub(super) fn render_editor_menu(&mut self, file_in_front: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let file = if file_in_front { self.shown_file(cx) } else { None };
        let view = cx.entity();
        let pane = self.editor_pane.read(cx);
        let (wrap, whitespace, tab_size, preview_tabs) = (pane.soft_wrap(), pane.show_whitespace(), pane.tab_size(), pane.preview_tabs());
        let (minimap, is_split, has_closed) = (pane.minimap_visible(), pane.is_split(), pane.has_closed_tabs());
        let outline_on = self.outline_is_open();
        let has_browsers = !self.browser_tab_ids().is_empty();
        let maximized = self.dock.maximized;
        let panel = self.project_panel.clone();
        ui::kit::shell::icon_button::icon_button("editor-menu", "more", false, cx).tooltip("Editor options").dropdown_menu(move |menu, window, cx| {
            let weak_view = view.downgrade();
            let menu = match &file {
                Some(file) => file_items(menu, &view, file, &panel, window, cx),
                None => menu,
            };
            let menu = menu
                .item(MiraiWindow::go_to_file_item(&weak_view))
                .item(action_item(&view, "Local history\u{2026}", |this, window, cx| this.open_local_history(window, cx)));
            let menu = if has_closed { menu.item(action_item(&view, "Reopen closed tab", |this, window, cx| this.on_reopen_closed_tab(&ReopenClosedTab, window, cx))) } else { menu };
            let menu = if file.is_some() { MiraiWindow::split_menu_items(menu.separator(), &view, is_split) } else { menu };
            let settings_view = view.clone();
            let tab_view = view.clone();
            let menu = menu
                .separator()
                .submenu("Editor settings", window, cx, move |submenu, _, _| {
                    submenu
                        .item(toggle_item(&settings_view, "Word wrap", wrap, |this, on, window, cx| this.set_editor_wrap(on, window, cx)))
                        .item(toggle_item(&settings_view, "Show whitespace", whitespace, |this, on, window, cx| this.set_editor_whitespace(on, window, cx)))
                        .item(toggle_item(&settings_view, "Minimap", minimap, |this, on, _, cx| this.set_editor_minimap(on, cx)))
                        .item(toggle_item(&settings_view, "Preview tabs", preview_tabs, |this, on, _, cx| this.set_editor_preview_tabs(on, cx)))
                })
                .submenu(format!("Tab size \u{b7} {tab_size}"), window, cx, move |mut submenu, _, _| {
                    for size in [2, 4, 8] {
                        let view = tab_view.clone();
                        submenu = submenu.item(PopupMenuItem::new(size.to_string()).checked(size == tab_size).on_click(move |_, _, cx| view.update(cx, |this, cx| this.set_editor_tab_size(size, cx))));
                    }
                    submenu
                })
                .item(toggle_item(&view, "Outline", outline_on, |this, _, window, cx| this.on_toggle_outline(&ToggleOutline, window, cx)))
                .item(action_item(&view, "Collapse all folders", |this, _, cx| this.project_panel.update(cx, |panel, cx| panel.collapse_all(cx))))
                .item(action_item(&view, "Deploy changes\u{2026}", |this, window, cx| this.on_deploy_changes(&DeployChanges, window, cx)));
            let menu = match file.as_ref().and_then(|file| file.server_state.as_ref().map(|state| (file, state))) {
                Some((file, state)) => crate::editor_header::server_menu_items(menu, &weak_view, &file.path, state),
                None => menu,
            };
            area_items(menu, &view, has_browsers, maximized)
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
}
