//! The row itself. Exactly one tab of all kinds is the active one.

use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::*;
use ui::kit::shell::tabs::{tab_bar, tab_strip_row};

use crate::dock_tabs::DockPane;
use crate::{MiraiWindow, Page};

impl MiraiWindow {
    pub(crate) fn render_dock_strip(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let editor_in_front = self.page == Page::Thread && self.dock.active_pane() != Some(DockPane::Browser);
        let diff_in_front = editor_in_front && self.git_diffs.is_showing();
        let file_in_front = editor_in_front && !diff_in_front && !self.project_focus.editor_blank;
        let mut tabs = self.file_row_tabs(file_in_front, cx);
        tabs.extend(self.render_git_diff_tabs(diff_in_front, cx));
        tabs.extend(self.render_browser_row_tabs(cx));
        tabs.extend(self.render_page_tabs(cx));
        let upload_status = crate::editor_split_upload::upload_status().filter(|_| file_in_front);
        let server_warning = if file_in_front { self.server_warning(cx) } else { None };
        let buttons = h_flex()
            .pl(px(4.))
            .gap(px(2.))
            .items_center()
            .children(upload_status.map(|status| div().px_1().text_size(px(12.)).text_color(cx.theme().muted_foreground).child(status)))
            .children(server_warning.map(|(label, color)| div().px_1().text_size(px(12.)).text_color(color).child(label)))
            .child(self.render_new_tab_menu(cx))
            .child(self.render_editor_menu(file_in_front, cx))
            .into_any_element();
        tab_bar(tab_strip_row("editor-tabs").children(tabs), Some(buttons), cx).capture_any_mouse_down(cx.listener(|this, _, _, cx| {
            // A menu opened from the row covers the page, so its picture is taken as the mouse goes down.
            if let Some(id) = this.dock.shown_browser_id().filter(|_| this.page == Page::Thread) {
                this.prewarm_browser_snapshot(id, cx);
            }
        }))
    }
}
