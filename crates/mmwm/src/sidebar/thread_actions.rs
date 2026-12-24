//! What you can do to a thread from its row: pin, archive, bring back, delete, open in the IDE.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::h_flex;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::*;
use hub::HubCall;

use crate::MmwmWindow;
use crate::data::projects::ThreadRowData;
use crate::kit::{Sound, icon_button, play};
use crate::look;
use crate::window::nav::Page;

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
        if self.page().thread_id() == Some(thread_id.as_str()) {
            self.go_to(Page::Home, window, cx);
        }
        self.tabs.retain(|tab| *tab != thread_id);
        self.hub.send(HubCall::ThreadDelete { thread_id });
        self.save_layout(cx);
    }

    /// Pin, archive and a menu with the rest; they take the age's place while the mouse is on the row.
    pub(crate) fn render_row_actions(&self, row: &ThreadRowData, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (pin_id, archive_id, pinned) = (row.id.clone(), row.id.clone(), row.pinned);
        let pin = icon_button(SharedString::from(format!("mmwm-pin-{}", row.id)), "pin", if pinned { "Unpin" } else { "Pin" }, 20., cx).on_click(cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            this.pin_thread(pin_id.clone(), !pinned);
        }));
        let archive = icon_button(SharedString::from(format!("mmwm-archive-{}", row.id)), "archive", "Archive", 20., cx).on_click(cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            this.archive_thread(archive_id.clone(), true, cx);
        }));
        h_flex().flex_none().items_center().child(pin).child(archive).child(self.render_row_menu(row, cx))
    }

    fn render_row_menu(&self, row: &ThreadRowData, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity();
        let (thread_id, folder) = (row.id.clone(), row.folder.clone());
        Button::new(SharedString::from(format!("mmwm-more-{}", row.id)))
            .ghost()
            .w(px(20.))
            .h(px(20.))
            .icon(ui::mirai_icon("more").size(px(14.)).text_color(look::muted(cx)))
            .on_click(|_, _, cx| cx.stop_propagation())
            .dropdown_menu(move |menu, _, _| {
                let delete = view.clone();
                let (open_thread, open_folder, delete_thread) = (thread_id.clone(), folder.clone(), thread_id.clone());
                ui::picker_menu(
                    menu.item(PopupMenuItem::new("Open IDE").on_click(move |_, _, cx| {
                        let (folder, thread_id) = (Some(open_folder.clone()), Some(open_thread.clone()));
                        cx.defer(move |cx| crate::open_ide(folder, thread_id, cx));
                    }))
                    .separator()
                    .item(PopupMenuItem::new("Delete").on_click(move |_, window, cx| delete.update(cx, |this, cx| this.delete_thread(delete_thread.clone(), window, cx)))),
                )
            })
    }
}
