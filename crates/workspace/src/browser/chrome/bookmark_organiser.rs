//! Moving bookmarks between folders: the "Move to folder" menu (the Bookmarks button's own submenu for the
//! page you are on, and each row's Move button) and the "Organise bookmarks…" dialog that lists them all.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dialog::{DialogClose, DialogFooter};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ui::kit::tokens;

use super::bookmarks_dropdown::link_label;
use crate::MiraiWindow;
use crate::browser::library::{Bookmark, EntryPath};

/// The folders on the bar, as (bar place, name).
pub(super) fn bookmark_folders(entries: &[Bookmark]) -> Vec<(usize, String)> {
    entries.iter().enumerate().filter(|(_, entry)| entry.folder).map(|(top, entry)| (top, link_label(entry))).collect()
}

/// One item per folder, "No folder" and "New folder…". The place the bookmark is now carries the check.
pub(super) fn bookmark_move_items(mut menu: PopupMenu, view: &Entity<MiraiWindow>, path: EntryPath, folders: &[(usize, String)]) -> PopupMenu {
    for (top, name) in folders {
        let (view, top) = (view.clone(), *top);
        let here = path.child.is_some() && path.top == top;
        menu = menu.item(PopupMenuItem::new(name.clone()).checked(here).on_click(move |_, _, cx| view.update(cx, |this, cx| this.change_bookmarks(cx, |library| library.move_entry(path, Some(top))))));
    }
    let (bar_view, new_view) = (view.clone(), view.clone());
    menu.item(PopupMenuItem::new("No folder").checked(path.child.is_none()).on_click(move |_, _, cx| bar_view.update(cx, |this, cx| this.change_bookmarks(cx, |library| library.move_entry(path, None)))))
        .separator()
        .item(PopupMenuItem::new("New folder…").icon(ui::mirai_icon("folder-plus")).on_click(move |_, window, cx| new_view.update(cx, |this, cx| this.move_bookmark_to_new_folder(path, window, cx))))
}

fn bookmark_row(view: &Entity<MiraiWindow>, path: EntryPath, bookmark: &Bookmark, folders: &[(usize, String)], cx: &App) -> AnyElement {
    let theme = cx.theme();
    let hover_background = ::theme::palette(cx).menu_hover;
    let key = path.top * 10_000 + path.child.map_or(0, |child| child + 1);
    let (menu_view, delete_view, folders) = (view.clone(), view.clone(), folders.to_vec());
    let text = v_flex()
        .flex_1()
        .min_w_0()
        .child(div().truncate().text_size(ui::kit::tokens::text_ui(cx)).text_color(theme.foreground).child(link_label(bookmark)))
        .child(div().truncate().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.muted_foreground).child(bookmark.url.clone()));
    let move_button = Button::new(("bookmark-move", key))
        .outline()
        .h(px(28.))
        .label("Move to")
        .dropdown_menu(move |menu, _, _| ui::picker_menu(bookmark_move_items(menu, &menu_view, path, &folders)));
    let delete_button = Button::new(("bookmark-delete", key))
        .ghost()
        .with_size(px(24.))
        .icon(ui::mirai_icon("trash").size(tokens::ICON_14))
        .tooltip("Delete bookmark")
        .on_click(move |_, _, cx| delete_view.update(cx, |this, cx| this.change_bookmarks(cx, |library| library.delete_entry(path))));
    h_flex()
        .id(("bookmark-row", key))
        .gap_2()
        .px_2()
        .py_1()
        .rounded(tokens::radius_md())
        .when(path.child.is_some(), |row| row.pl_6())
        .hover(move |row| row.bg(hover_background))
        .child(text)
        .child(move_button)
        .child(delete_button)
        .into_any_element()
}

fn section_heading(text: String, cx: &App) -> AnyElement {
    let theme = cx.theme();
    h_flex()
        .gap_1p5()
        .px_2()
        .pt_2()
        .pb_1()
        .text_size(ui::kit::tokens::text_ui_sm(cx))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.muted_foreground)
        .child(ui::mirai_icon("folder").size(tokens::ICON_14).text_color(theme.muted_foreground))
        .child(text)
        .into_any_element()
}

fn organiser_rows(view: &Entity<MiraiWindow>, entries: &[Bookmark], cx: &App) -> Vec<AnyElement> {
    let folders = bookmark_folders(entries);
    let mut rows = Vec::new();
    for (top, folder) in entries.iter().enumerate().filter(|(_, entry)| entry.folder) {
        rows.push(section_heading(link_label(folder), cx));
        if folder.children.is_empty() {
            rows.push(div().px_2().pl_6().py_1().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(cx.theme().muted_foreground).child("Empty folder").into_any_element());
        }
        for (child, bookmark) in folder.children.iter().enumerate() {
            rows.push(bookmark_row(view, EntryPath { top, child: Some(child) }, bookmark, &folders, cx));
        }
    }
    let loose: Vec<(usize, &Bookmark)> = entries.iter().enumerate().filter(|(_, entry)| !entry.folder).collect();
    if !loose.is_empty() {
        if !folders.is_empty() {
            rows.push(div().px_2().pt_2().pb_1().text_size(ui::kit::tokens::text_ui_sm(cx)).font_weight(FontWeight::MEDIUM).text_color(cx.theme().muted_foreground).child("No folder").into_any_element());
        }
        for (top, bookmark) in loose {
            rows.push(bookmark_row(view, EntryPath::on_bar(top), bookmark, &folders, cx));
        }
    }
    rows
}

impl MiraiWindow {
    /// Every bookmark by folder, each with Move to and Delete. The list redraws from the library, so it
    /// shows each change at once.
    pub(super) fn open_bookmark_organiser(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.entity();
        window.open_dialog(cx, move |dialog, _, cx| {
            let entries = view.read(cx).browser_shared.library.entries.clone();
            let rows = organiser_rows(&view, &entries, cx);
            let new_folder_view = view.clone();
            let body = if rows.is_empty() {
                div().px_2().py_1().text_size(ui::kit::tokens::text_ui(cx)).text_color(cx.theme().muted_foreground).child("No bookmarks yet. Press Ctrl+D on a page to bookmark it.").into_any_element()
            } else {
                v_flex().id("bookmark-organiser-list").max_h(px(420.)).overflow_y_scroll().children(rows).into_any_element()
            };
            let new_folder = Button::new("bookmark-organiser-new-folder")
                .ghost()
                .h(px(28.))
                .icon(ui::mirai_icon("folder-plus").size(tokens::ICON_14))
                .label("New folder")
                .on_click(move |_, window, cx| new_folder_view.update(cx, |this, cx| this.new_bookmark_folder(window, cx)));
            dialog.title("Organise bookmarks").w(px(480.)).child(v_flex().gap_2().child(h_flex().justify_end().child(new_folder)).child(body)).footer(DialogFooter::new().child(DialogClose::new().child(crate::dialogs::quiet_button("bookmark-organiser-close", "Done"))))
        });
    }
}
