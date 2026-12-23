//! What the search panel asks of the window. The panels themselves live in the right dock (see `right_dock.rs`).

use search_panel::SearchPanelEvent;

use crate::{MiraiWindow, NoticeExt as _};
use gpui_kit::*;

impl MiraiWindow {
    pub(crate) fn on_search_panel_event(&mut self, event: &SearchPanelEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            SearchPanelEvent::OpenAt { path, line } => self.open_file_at(path.clone(), Some(*line as u32), window, cx),
            SearchPanelEvent::Notice(message) => self.hub.read_notice(message.clone()),
            SearchPanelEvent::Replaced(paths) => self.editor_pane.update(cx, |pane, cx| paths.iter().for_each(|path| pane.reload_path(path, window, cx))),
            SearchPanelEvent::OpenInEditor { query, files } => {
                let files = files.iter().map(|(path, relative, lines)| editor_pane::SearchResultFile { path: path.clone(), relative: relative.clone(), lines: lines.clone() }).collect();
                self.editor_pane.update(cx, |pane, cx| pane.open_search_results(query.clone(), files, window, cx));
                self.open_dock_pane(crate::dock_tabs::DockPane::Explorer, cx);
                self.show_editor_notice(cx);
            }
        }
        cx.notify();
    }
}
