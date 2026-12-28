//! Tab state beyond open and close: pinned tabs, reopen closed tab, large-file banner, auto-save helpers.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::*;
use std::path::PathBuf;
use std::time::Duration;

use crate::{EditorPane, OpenFile};

const CLOSED_HISTORY: usize = 20;

impl OpenFile {
    pub fn is_pinned(&self) -> bool {
        self.pinned
    }
}

impl EditorPane {
    pub(crate) fn remember_closed(&mut self, path: PathBuf) {
        self.closed_paths.retain(|known| *known != path);
        self.closed_paths.push(path);
        if self.closed_paths.len() > CLOSED_HISTORY {
            self.closed_paths.remove(0);
        }
    }

    pub fn has_closed_tabs(&self) -> bool {
        !self.closed_paths.is_empty()
    }

    /// Ctrl+Shift+T: opens the most recently closed file that still exists and is not open. False = nothing to reopen.
    pub fn reopen_closed(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        while let Some(path) = self.closed_paths.pop() {
            if self.files.iter().any(|file| file.path == path) || !path.is_file() {
                continue;
            }
            match self.open(path, window, cx) {
                Ok(()) => {
                    if let Some(file) = self.files.get_mut(self.active) {
                        file.preview = false;
                    }
                    cx.notify();
                    return true;
                }
                Err(message) => self.notice = Some(message),
            }
        }
        false
    }

    pub fn is_pinned(&self, index: usize) -> bool {
        self.files.get(index).is_some_and(|file| file.pinned)
    }

    /// Pinned tabs sit together at the left.
    pub fn toggle_pin(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(file) = self.files.get_mut(index) else { return };
        file.pinned = !file.pinned;
        file.preview = false;
        let now_pinned = file.pinned;
        let pinned_count = self.files.iter().filter(|file| file.pinned).count();
        let target = if now_pinned { pinned_count - 1 } else { pinned_count.min(self.files.len() - 1) };
        self.active = ui::reorder_tabs(&mut self.files, self.active, index, target);
        cx.notify();
    }

    /// Indexes of unsaved real files that nobody typed in for `idle`.
    pub fn dirty_idle_indexes(&self, idle: Duration) -> Vec<usize> {
        let idle_enough = |file: &OpenFile| file.edited_at.is_none_or(|edited| edited.elapsed() >= idle);
        self.files.iter().enumerate().filter(|(_, file)| file.dirty && !file.read_only && !file.large_readonly && idle_enough(file)).map(|(index, _)| index).collect()
    }

    pub fn dirty_indexes(&self) -> Vec<usize> {
        self.dirty_idle_indexes(Duration::ZERO)
    }

    /// Cursor line has a language server diagnostic: the path row shows a light bulb.
    pub fn has_diagnostic_at_cursor(&self, cx: &App) -> bool {
        let Some(file) = self.files.get(self.active) else { return false };
        let Some(server) = &file.server else { return false };
        let line = file.editor.read(cx).cursor_position().line;
        server.client.diagnostics(&file.path).iter().any(|diagnostic| diagnostic.range.start.line <= line && line <= diagnostic.range.end.line)
    }

    pub fn is_active_large_readonly(&self) -> bool {
        self.files.get(self.active).is_some_and(|file| file.large_readonly)
    }

    fn open_large_file_anyway(&mut self, cx: &mut Context<Self>) {
        if let Some(file) = self.files.get_mut(self.active).filter(|file| !file.very_large) {
            file.large_readonly = false;
        }
        cx.notify();
    }

    pub(crate) fn render_large_file_banner(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.is_active_large_readonly() {
            return None;
        }
        let theme = cx.theme();
        let very_large = self.files.get(self.active).is_some_and(|file| file.very_large);
        let message = if very_large { "Very large file (over 20 MB) \u{2014} opened read-only" } else { "Large file \u{2014} read-only" };
        let banner = h_flex()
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
            .child(div().flex_1().min_w_0().truncate().child(message))
            .children((!very_large).then(|| Button::new("open-large-anyway").ghost().label("Open anyway (editable)").on_click(cx.listener(|this, _, _, cx| this.open_large_file_anyway(cx)))));
        Some(banner.into_any_element())
    }
}
