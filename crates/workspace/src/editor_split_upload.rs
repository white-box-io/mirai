//! Editor extras: Ctrl+Tab recent files, split toggle, and "Upload on save" for server-linked files.

use std::path::PathBuf;
use std::sync::Mutex;

use editor_pane::SplitDirection;
use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::*;

use crate::MiraiWindow;
use crate::keymap::{CycleRecentFile, SplitDown, ToggleSplit};

/// What the tab row shows while a save uploads: "Uploading…" then "Uploaded" (or a failure word).
static UPLOAD_STATUS: Mutex<Option<&'static str>> = Mutex::new(None);

pub(crate) fn upload_status() -> Option<&'static str> {
    UPLOAD_STATUS.lock().ok().and_then(|status| *status)
}

fn set_upload_status(status: Option<&'static str>) {
    if let Ok(mut current) = UPLOAD_STATUS.lock() {
        *current = status;
    }
}

/// Called when an upload batch ends.
pub(crate) fn finish_upload_status(all_uploaded: bool) {
    if upload_status() == Some("Uploading…") {
        set_upload_status(Some(if all_uploaded { "Uploaded" } else { "Not uploaded" }));
    }
}

impl MiraiWindow {
    pub(crate) fn on_cycle_recent_file(&mut self, _: &CycleRecentFile, window: &mut Window, cx: &mut Context<Self>) {
        if !self.showing_file(cx) {
            self.open_recent_thread(cx);
            return;
        }
        let open_files: Vec<PathBuf> = self.editor_pane.read(cx).files().iter().map(|file| file.path().to_path_buf()).collect();
        if let Some(next) = crate::recent_files::next_in_cycle(&open_files) {
            self.open_file(next, window, cx);
        }
    }

    pub(crate) fn on_toggle_split(&mut self, _: &ToggleSplit, _: &mut Window, cx: &mut Context<Self>) {
        self.toggle_editor_split(cx);
    }

    pub(crate) fn on_split_down(&mut self, _: &SplitDown, _: &mut Window, cx: &mut Context<Self>) {
        self.split_editor(SplitDirection::Down, cx);
    }

    pub(crate) fn toggle_editor_split(&mut self, cx: &mut Context<Self>) {
        if self.showing_file(cx) {
            self.editor_pane.update(cx, |pane, cx| pane.toggle_split(cx));
            cx.notify();
        }
    }

    pub(crate) fn split_editor(&mut self, direction: SplitDirection, cx: &mut Context<Self>) {
        if self.showing_file(cx) {
            self.editor_pane.update(cx, |pane, cx| pane.split(direction, cx));
            cx.notify();
        }
    }

    pub(crate) fn close_editor_split(&mut self, cx: &mut Context<Self>) {
        self.editor_pane.update(cx, |pane, cx| pane.close_split(cx));
        cx.notify();
    }

    /// "Split right", "Split down" and, while split, "Close split".
    pub(crate) fn split_menu_items(menu: PopupMenu, view: &Entity<Self>, is_split: bool) -> PopupMenu {
        let (right_view, down_view, close_view) = (view.clone(), view.clone(), view.clone());
        let menu = menu
            .item(PopupMenuItem::new("Split right").on_click(move |_, _, cx| right_view.update(cx, |this, cx| this.split_editor(SplitDirection::Right, cx))))
            .item(PopupMenuItem::new("Split down").on_click(move |_, _, cx| down_view.update(cx, |this, cx| this.split_editor(SplitDirection::Down, cx))));
        if !is_split {
            return menu;
        }
        menu.item(PopupMenuItem::new("Close split").on_click(move |_, _, cx| close_view.update(cx, |this, cx| this.close_editor_split(cx))))
    }

    /// After a successful save: uploads that one file (not forced) when the setting is on and the folder is linked.
    pub(crate) fn upload_after_save(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let project_choice = office::connection::link_holding(&path.to_string_lossy()).and_then(|link| link.upload_on_save);
        let upload_on = project_choice.unwrap_or_else(|| agent::store::load_preferences().upload_on_save);
        if !upload_on || !crate::editor_header::is_linked_to_server(&path) {
            return;
        }
        set_upload_status(Some("Uploading…"));
        self.upload_after_check(vec![path], crate::upload_check::PreflightMode::SaveGate, window, cx);
    }
}
