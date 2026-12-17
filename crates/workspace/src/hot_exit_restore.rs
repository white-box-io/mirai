//! Hot exit, window side: on start, files with unsaved text from the last session open again with that text.

use crate::dock_tabs::DockPane;
use crate::{MiraiWindow, NoticeExt as _};
use gpui_kit::*;

impl MiraiWindow {
    pub(crate) fn restore_unsaved_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if agent::store::load_preferences().hot_exit_off {
            return;
        }
        let restored = self.editor_pane.update(cx, |pane, cx| pane.restore_unsaved(window, cx));
        if restored == 0 {
            return;
        }
        self.project_focus.editor_blank = false;
        self.open_dock_pane(DockPane::Explorer, cx);
        self.start_auto_save(window, cx);
        let files = if restored == 1 { "1 file".to_string() } else { format!("{restored} files") };
        self.hub.read_notice(format!("Brought back unsaved changes in {files}"));
        cx.notify();
    }
}
