//! The main window's side of multi work mode (mmwm, its own window from the `mmwm` crate): the title bar button
//! and Ctrl+Alt+M open it, and its "Open IDE" and Settings come back here. Closing the main window keeps mmwm
//! open; "Open IDE" then opens the main window again.

use std::rc::Rc;

use gpui_kit::*;
use hub::{HubCall, HubHandle, ProjectCall};

use crate::{MiraiWindow, SettingsTab};

/// The open main window, for mmwm's "Open IDE".
struct MainWindowRef(AnyWindowHandle, WeakEntity<MiraiWindow>);

impl Global for MainWindowRef {}

/// Called each time the main window opens: remembers it and tells mmwm how to reach it.
pub(crate) fn register_main_window(handle: AnyWindowHandle, view: &Entity<MiraiWindow>, hub: HubHandle, cx: &mut App) {
    cx.set_global(MainWindowRef(handle, view.downgrade()));
    let open_hub = hub.clone();
    mmwm::set_open_ide(Rc::new(move |folder, thread_id, cx| show_in_main_window(open_hub.clone(), Shown::Thread { folder, thread_id }, cx)), cx);
    let chip_hub = hub.clone();
    mmwm::set_model_chip(Rc::new(move |thread_id, compact, cx| crate::session_chips::model_chip_for_thread("mmwm-model-picker", &chip_hub, &thread_id, compact, cx)), cx);
    let draft_hub = hub.clone();
    mmwm::set_draft_model_chip(Rc::new(move |choice, on_pick, compact, cx| crate::session_chips::model_chip_for_draft("mmwm-draft-model-picker", &draft_hub, choice, on_pick, compact, cx)), cx);
    mmwm::set_open_settings(Rc::new(move |cx| show_in_main_window(hub.clone(), Shown::Settings, cx)), cx);
}

#[derive(Clone)]
enum Shown {
    Thread { folder: Option<String>, thread_id: Option<String> },
    Settings,
}

/// Brings the main window up on what mmwm asked for; opens it first when it was closed.
fn show_in_main_window(hub: HubHandle, shown: Shown, cx: &mut App) {
    if try_show(&shown, cx) {
        return;
    }
    crate::open_main_window(hub, cx);
    cx.defer(move |cx| {
        try_show(&shown, cx);
    });
}

fn try_show(shown: &Shown, cx: &mut App) -> bool {
    let Some(MainWindowRef(handle, view)) = cx.try_global::<MainWindowRef>() else { return false };
    let (handle, view) = (*handle, view.clone());
    let Some(view) = view.upgrade() else { return false };
    let shown = shown.clone();
    handle
        .update(cx, |_, window, cx| {
            window.activate_window();
            view.update(cx, |this, cx| match shown {
                Shown::Thread { folder, thread_id } => this.show_from_mmwm(folder, thread_id, cx),
                Shown::Settings => this.open_settings(SettingsTab::Look, cx),
            });
        })
        .is_ok()
}

impl MiraiWindow {
    /// The thread mmwm showed, or a new chat in its project when it showed Home.
    fn show_from_mmwm(&mut self, folder: Option<String>, thread_id: Option<String>, cx: &mut Context<Self>) {
        match (thread_id, folder) {
            (Some(thread_id), _) => self.open_thread(thread_id, cx),
            (None, Some(folder)) => {
                self.hub.send(HubCall::Project(ProjectCall::Select { folder }));
                self.selected_thread = None;
                self.chat_open = true;
                cx.notify();
            }
            (None, None) => {}
        }
    }

    pub(crate) fn open_multi_work_mode(&mut self, cx: &mut Context<Self>) {
        let hub = self.hub.clone();
        cx.defer(move |cx| mmwm::open_mmwm_window(hub, cx));
    }

    pub(crate) fn on_open_multi_work_mode(&mut self, _: &crate::keymap::OpenMultiWorkMode, _: &mut Window, cx: &mut Context<Self>) {
        self.open_multi_work_mode(cx);
    }
}
