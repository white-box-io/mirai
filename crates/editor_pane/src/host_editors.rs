//! Tells the extension host which editors are on screen, where their selections are, and when a file was saved.

use super::*;

use gpui_component::input::{EditorState, RopeExt as _};
use vscode_exthost::docs::editors::{EditorView, Selection};

impl EditorPane {
    /// The active tab and the split pane's file. Cheap to call often: only differences reach the host.
    pub(crate) fn report_host_editors(&self, cx: &App) {
        let Some(running) = self.host.running() else { return };
        let active = self.files.get(self.active);
        let split = self.files.iter().find(|file| self.split.as_deref() == Some(file.path.as_path()) && active.is_none_or(|active| active.path != file.path));
        let views = active.into_iter().chain(split).filter_map(|file| {
            let key = file.host_doc.as_ref()?.key.clone();
            Some(EditorView { key, selection: selection_of(file.editor.read(cx)) })
        });
        let active_key = active.and_then(|file| file.host_doc.as_ref()).map(|doc| doc.key.clone());
        running.docs.show_editors(views.collect(), active_key);
    }

    /// Deferred, so edits the save itself made (trimmed spaces, formatting) reach the host before the save does.
    pub(crate) fn report_host_saved(&self, editor_id: EntityId, cx: &mut Context<Self>) {
        let pane = cx.entity();
        cx.defer(move |cx| {
            let pane = pane.read(cx);
            let Some(running) = pane.host.running() else { return };
            let file = pane.files.iter().find(|file| file.editor.entity_id() == editor_id);
            if let Some(doc) = file.and_then(|file| file.host_doc.as_ref()) {
                running.docs.saved(&doc.key);
            }
        });
    }
}

/// 1-based line and UTF-16 column of the selection's anchor and caret.
fn selection_of(editor: &EditorState) -> Selection {
    let text = editor.text();
    let line_and_column = |offset: usize| {
        let row = text.offset_to_point(offset).row;
        let column = text.offset_to_offset_utf16(offset) - text.offset_to_offset_utf16(text.line_start_offset(row));
        (row + 1, column + 1)
    };
    let range = editor.selected_range();
    let caret = editor.cursor();
    let anchor = if caret == range.start { range.end } else { range.start };
    let (anchor_line, anchor_column) = line_and_column(anchor);
    let (active_line, active_column) = line_and_column(caret);
    Selection { anchor_line, anchor_column, active_line, active_column }
}
