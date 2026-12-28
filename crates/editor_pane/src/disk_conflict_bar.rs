//! The bar for a file that changed on disk while the tab has unsaved edits: Reload or Keep mine.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::*;
use std::path::PathBuf;

use crate::{EditorPane, modified_time};

impl EditorPane {
    /// Dirty files whose disk copy changed since the tab last read or saved it. Called by the file watch.
    pub(crate) fn flag_disk_conflicts(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        let new_conflicts: Vec<PathBuf> = paths.into_iter().filter(|path| !self.disk_conflicts.contains(path)).collect();
        if new_conflicts.is_empty() {
            return;
        }
        self.disk_conflicts.extend(new_conflicts);
        cx.notify();
    }

    fn active_conflict_path(&self) -> Option<PathBuf> {
        let file = self.files.get(self.active)?;
        (file.dirty && self.disk_conflicts.contains(&file.path)).then(|| file.path.clone())
    }

    fn reload_over_my_edits(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.disk_conflicts.retain(|conflict| *conflict != path);
        self.reload_path(&path, window, cx);
    }

    /// Keeps the edits: the disk copy counts as seen, so the next save overwrites it.
    fn keep_my_edits(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.disk_conflicts.retain(|conflict| *conflict != path);
        if let Some(file) = self.files.iter_mut().find(|file| file.path == path) {
            file.seen_modified = modified_time(&path);
        }
        cx.notify();
    }

    pub(crate) fn render_disk_conflict_bar(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.disk_conflicts.retain(|path| self.files.iter().any(|file| file.path == *path && file.dirty));
        let path = self.active_conflict_path()?;
        let theme = cx.theme();
        let (reload_path, keep_path) = (path.clone(), path);
        let bar = h_flex()
            .w_full()
            .flex_none()
            .px_3()
            .py_1()
            .gap_2()
            .items_center()
            .border_b_1()
            .border_color(theme.border)
            .bg(theme.warning.opacity(0.1))
            .text_size(ui::kit::tokens::text_ui_sm(cx))
            .child(ui::mirai_icon("warning").text_color(theme.warning))
            .child(div().flex_1().min_w_0().truncate().child("File changed on disk"))
            .child(Button::new("disk-conflict-reload").ghost().label("Reload").on_click(cx.listener(move |this, _, window, cx| this.reload_over_my_edits(reload_path.clone(), window, cx))))
            .child(Button::new("disk-conflict-keep").ghost().label("Keep mine").on_click(cx.listener(move |this, _, _, cx| this.keep_my_edits(keep_path.clone(), cx))));
        Some(bar.into_any_element())
    }
}
