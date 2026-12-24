//! What you can do to a thread from its row: pin, archive, bring back, rename, copy its title, delete, open in the
//! IDE. The "..." menu and the right-click menu are the same menu.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::h_flex;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::*;
use hub::HubCall;

use crate::MmwmWindow;
use crate::data::projects::ThreadRowData;
use crate::kit::{Sound, icon_button, play};
use crate::look;
use crate::window::nav::Page;
use crate::window::regions::Region;

/// A thread being renamed in its row.
pub(super) struct Renaming {
    pub thread_id: String,
    pub input: Entity<InputState>,
    _subscription: Subscription,
}

impl MmwmWindow {
    pub(crate) fn pin_thread(&mut self, thread_id: String, pinned: bool) {
        play(Sound::Toggle);
        self.hub.send(HubCall::ThreadPin { thread_id, pinned });
    }

    /// Archives the thread (its tab closes), or brings it back to Running.
    pub(crate) fn archive_thread(&mut self, thread_id: String, archived: bool, cx: &mut Context<Self>) {
        play(if archived { Sound::Removed } else { Sound::Confirm });
        if archived {
            self.brought_back.remove(&thread_id);
            self.tabs.retain(|tab| *tab != thread_id || self.nav.current().thread_id() == Some(thread_id.as_str()));
        } else {
            self.brought_back.insert(thread_id.clone());
        }
        self.hub.send(HubCall::ThreadArchive { thread_id, archived });
        self.save_layout(cx);
    }

    pub(crate) fn delete_thread(&mut self, thread_id: String, window: &mut Window, cx: &mut Context<Self>) {
        play(Sound::Deleted);
        self.sidebar.confirm_delete = None;
        if self.page().thread_id() == Some(thread_id.as_str()) {
            self.go_to(Page::Home, window, cx);
        }
        self.tabs.retain(|tab| *tab != thread_id);
        self.hub.send(HubCall::ThreadDelete { thread_id });
        self.save_layout(cx);
    }

    /// Delete asks first, in the row itself.
    fn ask_to_delete(&mut self, thread_id: String, cx: &mut Context<Self>) {
        play(Sound::DialogOpen);
        self.sidebar.confirm_delete = Some(thread_id);
        self.redraw(Region::Sidebar, cx);
    }

    pub(super) fn cancel_delete(&mut self, cx: &mut Context<Self>) {
        self.sidebar.confirm_delete = None;
        self.redraw(Region::Sidebar, cx);
    }

    /// The title becomes a text box; Enter keeps the new name, Esc or clicking away keeps the old one.
    fn start_rename(&mut self, thread_id: String, title: String, window: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| InputState::new(window, cx).default_value(title));
        input.update(cx, |input, cx| input.focus(window, cx));
        let subscription = cx.subscribe_in(&input, window, |this, _, event: &InputEvent, _, cx| match event {
            InputEvent::PressEnter { .. } => this.finish_rename(true, cx),
            InputEvent::Blur => this.finish_rename(false, cx),
            _ => {}
        });
        self.sidebar.renaming = Some(Renaming { thread_id, input, _subscription: subscription });
        self.redraw(Region::Sidebar, cx);
    }

    pub(super) fn finish_rename(&mut self, keep: bool, cx: &mut Context<Self>) {
        let Some(renaming) = self.sidebar.renaming.take() else { return };
        let title = renaming.input.read(cx).value().trim().to_string();
        if keep && !title.is_empty() {
            play(Sound::Confirm);
            self.hub.send(HubCall::ThreadRename { thread_id: renaming.thread_id, title });
        }
        self.redraw(Region::Sidebar, cx);
    }

    /// The row with an open menu keeps its buttons and hides its card, so the menu stays put and readable.
    fn set_menu_open(&mut self, thread_id: &str, open: bool, cx: &mut Context<Self>) {
        match open {
            true => {
                self.sidebar.menu_for = Some(thread_id.to_string());
                self.sidebar.card_for = None;
            }
            false if self.sidebar.menu_for.as_deref() == Some(thread_id) => self.sidebar.menu_for = None,
            false => {}
        }
        self.redraw(Region::Sidebar, cx);
    }

    /// Pin, archive and a menu with the rest; they take the age's place while the mouse is on the row.
    pub(crate) fn render_row_actions(&self, row: &ThreadRowData, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (pin_id, archive_id, pinned) = (row.id.clone(), row.id.clone(), row.pinned);
        let pin_color = if pinned { look::ink(cx) } else { look::muted(cx) };
        let pin = icon_button(SharedString::from(format!("mmwm-pin-{}", row.id)), "pin", if pinned { "Unpin" } else { "Pin" }, 20., cx).text_color(pin_color).on_click(cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            this.pin_thread(pin_id.clone(), !pinned);
            this.redraw(Region::Sidebar, cx);
        }));
        let archive = icon_button(SharedString::from(format!("mmwm-archive-{}", row.id)), "archive", "Archive", 20., cx).on_click(cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            this.archive_thread(archive_id.clone(), true, cx);
            this.redraw(Region::Sidebar, cx);
        }));
        h_flex().flex_none().items_center().child(pin).child(archive).child(self.render_row_menu(row, cx))
    }

    fn render_row_menu(&self, row: &ThreadRowData, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (view, menu_view, row_for_menu, open_id) = (cx.entity(), cx.entity(), row.clone(), row.id.clone());
        Button::new(SharedString::from(format!("mmwm-more-{}", row.id)))
            .ghost()
            .w(px(20.))
            .h(px(20.))
            .icon(ui::mirai_icon("more").size(px(14.)).text_color(look::muted(cx)))
            .tooltip("Thread actions")
            .on_click(|_, _, cx| cx.stop_propagation())
            .dropdown_menu(move |menu, _, _| thread_menu(menu, &row_for_menu, &menu_view))
            .on_open_change(move |open, _, cx| view.update(cx, |this, cx| this.set_menu_open(&open_id, *open, cx)))
    }
}

/// Every action on one thread, for the "..." menu and the right-click menu alike.
pub(super) fn thread_menu(menu: PopupMenu, row: &ThreadRowData, view: &Entity<MmwmWindow>) -> PopupMenu {
    play(Sound::MenuOpen);
    let id = row.id.clone();
    let act = |label: &'static str, run: fn(&mut MmwmWindow, &ThreadRowData, &mut Window, &mut Context<MmwmWindow>)| {
        let (view, row) = (view.clone(), row.clone());
        PopupMenuItem::new(label).on_click(move |_, window, cx| view.update(cx, |this, cx| run(this, &row, window, cx)))
    };
    let title = row.title.clone();
    let (folder, open_id) = (row.folder.clone(), id.clone());
    let menu = menu
        .item(act("Open", |this, row, window, cx| this.open_thread(row.id.clone(), window, cx)))
        .item(PopupMenuItem::new("Open IDE").on_click(move |_, _, cx| {
            let (folder, thread_id) = (Some(folder.clone()), Some(open_id.clone()));
            cx.defer(move |cx| crate::open_ide(folder, thread_id, cx));
        }))
        .separator()
        .item(act("Rename…", |this, row, window, cx| this.start_rename(row.id.clone(), row.title.clone(), window, cx)))
        .item(act(if row.pinned { "Unpin" } else { "Pin" }, |this, row, _, cx| {
            this.pin_thread(row.id.clone(), !row.pinned);
            this.redraw(Region::Sidebar, cx);
        }))
        .item(act("Archive", |this, row, _, cx| this.archive_thread(row.id.clone(), true, cx)))
        .item(PopupMenuItem::new("Copy title").on_click(move |_, _, cx| {
            play(Sound::Copied);
            cx.write_to_clipboard(ClipboardItem::new_string(title.clone()));
        }));
    let menu = group_items(menu, row, view).separator().item(act("Delete…", |this, row, _, cx| this.ask_to_delete(row.id.clone(), cx)));
    ui::picker_menu(menu)
}

/// Move the thread into one of its project's groups, or out of its group. New groups are made in the main window.
fn group_items(menu: PopupMenu, row: &ThreadRowData, view: &Entity<MmwmWindow>) -> PopupMenu {
    if row.project_groups.is_empty() {
        return menu;
    }
    let mut menu = menu.separator().label("Group");
    for group in &row.project_groups {
        let (view, thread_id, group_id) = (view.clone(), row.id.clone(), group.id.clone());
        let checked = row.group_id.as_deref() == Some(group.id.as_str());
        menu = menu.item(PopupMenuItem::new(group.name.clone()).checked(checked).on_click(move |_, _, cx| {
            play(Sound::Toggle);
            view.read(cx).hub.send(HubCall::ThreadSetGroup { thread_id: thread_id.clone(), group_id: Some(group_id.clone()) });
        }));
    }
    if row.group_id.is_some() {
        let (view, thread_id) = (view.clone(), row.id.clone());
        menu = menu.item(PopupMenuItem::new("No group").on_click(move |_, _, cx| {
            play(Sound::Toggle);
            view.read(cx).hub.send(HubCall::ThreadSetGroup { thread_id: thread_id.clone(), group_id: None });
        }));
    }
    menu
}
