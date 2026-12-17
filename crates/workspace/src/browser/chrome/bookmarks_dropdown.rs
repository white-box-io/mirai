//! The toolbar's Bookmarks button: bookmark this page and move it to a folder, search, organise, folders
//! with their links, import and export.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Placement, Sizable as _};
use gpui_kit::*;
use ui::kit::tokens;

use super::bookmark_organiser::{bookmark_folders, bookmark_move_items};
use crate::MiraiWindow;
use crate::browser::library::{Bookmark, EntryPath};

const BOOKMARKS_ICON: Pixels = px(18.);

pub(super) fn link_label(bookmark: &Bookmark) -> String {
    let text = if bookmark.title.trim().is_empty() { &bookmark.url } else { &bookmark.title };
    text.trim().to_string()
}

fn open_link_item(view: &Entity<MiraiWindow>, bookmark: &Bookmark) -> PopupMenuItem {
    let (view, url) = (view.clone(), bookmark.url.clone());
    PopupMenuItem::new(link_label(bookmark)).on_click(move |_, _, cx| {
        view.update(cx, |this, cx| {
            this.browser_navigate(url.clone(), cx);
        })
    })
}

fn folder_submenu(menu: PopupMenu, view: &Entity<MiraiWindow>, top: usize, folder: &Bookmark, window: &mut Window, cx: &mut Context<PopupMenu>) -> PopupMenu {
    let (view, children) = (view.clone(), folder.children.clone());
    menu.submenu_with_icon(Some(ui::mirai_icon("folder")), link_label(folder), window, cx, move |mut submenu, _, _| {
        for child in &children {
            submenu = submenu.item(open_link_item(&view, child));
        }
        if children.is_empty() {
            submenu = submenu.item(PopupMenuItem::new("Empty folder").disabled(true));
        }
        let (rename_view, delete_view) = (view.clone(), view.clone());
        let path = EntryPath::on_bar(top);
        submenu
            .separator()
            .item(PopupMenuItem::new("Rename").on_click(move |_, window, cx| rename_view.update(cx, |this, cx| this.rename_bookmark_folder(path, window, cx))))
            .item(PopupMenuItem::new("Delete").on_click(move |_, _, cx| delete_view.update(cx, |this, cx| this.change_bookmarks(cx, |library| library.delete_entry(path)))))
    })
}

/// Where this tab's page is bookmarked, read when the menu opens so it is never out of date.
fn current_page_path(view: &Entity<MiraiWindow>, id: u32, cx: &App) -> Option<EntryPath> {
    let window = view.read(cx);
    let url = window.browsers.get(&id)?.saved_url();
    window.browser_shared.library.page_path(&url)
}

fn build_bookmarks_menu(menu: PopupMenu, view: &Entity<MiraiWindow>, id: u32, window: &mut Window, cx: &mut Context<PopupMenu>) -> PopupMenu {
    let entries = view.read(cx).browser_shared.library.entries.clone();
    let page = current_page_path(view, id, cx);
    let (toggle_view, search_view, organise_view, folder_view, import_view, export_view) = (view.clone(), view.clone(), view.clone(), view.clone(), view.clone(), view.clone());
    let toggle_label = if page.is_some() { "Remove bookmark  Ctrl+D" } else { "Bookmark this page  Ctrl+D" };
    let mut menu = menu
        .min_w(px(260.))
        .max_h(px(520.))
        .scrollable(true)
        .item(PopupMenuItem::new(toggle_label).on_click(move |_, _, cx| toggle_view.update(cx, |this, cx| this.browser_toggle_bookmark(id, cx))));
    if let Some(path) = page {
        let (move_view, folders) = (view.clone(), bookmark_folders(&entries));
        menu = menu.submenu_with_icon(Some(ui::mirai_icon("folder")), "Move this page to…", window, cx, move |submenu, _, _| bookmark_move_items(submenu, &move_view, path, &folders));
    }
    let mut menu = menu
        .item(PopupMenuItem::new("Search bookmarks…").on_click(move |_, window, cx| search_view.update(cx, |this, cx| this.open_bookmark_search(window, cx))))
        .item(PopupMenuItem::new("Organise bookmarks…").on_click(move |_, window, cx| organise_view.update(cx, |this, cx| this.open_bookmark_organiser(window, cx))))
        .separator()
        .label("FOLDERS")
        .item(PopupMenuItem::new("New folder…").icon(ui::mirai_icon("folder-plus")).on_click(move |_, window, cx| folder_view.update(cx, |this, cx| this.new_bookmark_folder(window, cx))));
    for (top, entry) in entries.iter().enumerate().filter(|(_, entry)| entry.folder) {
        menu = folder_submenu(menu, view, top, entry, window, cx);
    }
    for entry in entries.iter().filter(|entry| !entry.folder) {
        menu = menu.item(open_link_item(view, entry));
    }
    menu.separator()
        .item(PopupMenuItem::new("Import bookmarks…").on_click(move |_, _, cx| import_view.update(cx, |this, cx| this.import_bookmarks_from_file(cx))))
        .item(PopupMenuItem::new("Export bookmarks…").on_click(move |_, _, cx| export_view.update(cx, |this, cx| this.export_bookmarks_to_file(cx))))
}

impl MiraiWindow {
    pub(super) fn render_bookmarks_button(&mut self, id: u32, cx: &mut Context<Self>) -> AnyElement {
        let view = cx.entity();
        Button::new("browser-bookmarks")
            .ghost()
            .with_size(ui::ICON_BUTTON)
            .rounded(tokens::button_radius())
            .icon(ui::mirai_icon("browser-bookmarks").size(BOOKMARKS_ICON).text_color(cx.theme().muted_foreground))
            .tooltip("Bookmarks")
            .tooltip_placement(Placement::Bottom)
            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, window, cx| build_bookmarks_menu(menu, &view, id, window, cx))
            .into_any_element()
    }
}
