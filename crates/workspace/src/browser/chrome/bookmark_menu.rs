//! The small name dialog behind "New folder…", folder Rename and "Move to new folder", and the bookmark changes they make.

use std::rc::Rc;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dialog::{DialogAction, DialogClose, DialogFooter};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::WindowExt as _;
use gpui_kit::*;

use crate::MiraiWindow;
use crate::browser::library::{EntryPath, Library};

type NameAccepted = Rc<dyn Fn(&mut MiraiWindow, String, &mut Context<MiraiWindow>)>;

impl MiraiWindow {
    pub(super) fn change_bookmarks(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Library)) {
        change(&mut self.browser_shared.library);
        cx.notify();
    }

    fn ask_bookmark_name(&mut self, (title, ok_label): (&'static str, &'static str), initial: String, on_accept: NameAccepted, window: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Name"));
        input.update(cx, |state, cx| state.set_value(initial, window, cx));
        input.read(cx).focus_handle(cx).focus(window, cx);
        let view = cx.entity();
        let accept_on_enter = on_accept.clone();
        cx.subscribe_in(&input, window, move |this, input, event: &InputEvent, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                let text = input.read(cx).value().to_string();
                accept_on_enter(this, text, cx);
                window.close_dialog(cx);
            }
        })
        .detach();
        window.open_dialog(cx, move |dialog, _, _| {
            let (input, view, on_accept) = (input.clone(), view.clone(), on_accept.clone());
            dialog
                .title(title)
                .w(px(360.))
                .child(Input::new(&input).h(px(28.)))
                .footer(
                    DialogFooter::new()
                        .child(DialogClose::new().child(crate::dialogs::quiet_button("bookmark-name-cancel", "Cancel")))
                        .child(DialogAction::new().child(crate::dialogs::dialog_button("bookmark-name-ok", ok_label).primary())),
                )
                .on_ok(move |_, _, cx| {
                    let text = input.read(cx).value().to_string();
                    view.update(cx, |this, cx| on_accept(this, text, cx));
                    true
                })
        });
    }

    pub(super) fn rename_bookmark_folder(&mut self, path: EntryPath, window: &mut Window, cx: &mut Context<Self>) {
        let Some(current) = self.browser_shared.library.entry(path).map(|entry| entry.title.clone()) else { return };
        let on_accept: NameAccepted = Rc::new(move |this, name, cx| this.change_bookmarks(cx, |library| library.rename_entry(path, &name)));
        self.ask_bookmark_name(("Rename folder", "Rename"), current, on_accept, window, cx);
    }

    /// Asks for a folder name, then moves the bookmark there (a folder with that name is reused).
    pub(super) fn move_bookmark_to_new_folder(&mut self, path: EntryPath, window: &mut Window, cx: &mut Context<Self>) {
        let on_accept: NameAccepted = Rc::new(move |this, name, cx| this.change_bookmarks(cx, |library| library.move_entry_to_new_folder(path, &name)));
        self.ask_bookmark_name(("Move to new folder", "Move"), String::new(), on_accept, window, cx);
    }

    pub(super) fn new_bookmark_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let on_accept: NameAccepted = Rc::new(|this, name, cx| this.change_bookmarks(cx, |library| library.add_folder(&name)));
        self.ask_bookmark_name(("New folder", "Create"), String::new(), on_accept, window, cx);
    }
}
