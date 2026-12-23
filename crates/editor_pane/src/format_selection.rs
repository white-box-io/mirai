//! Format Selection (Ctrl+K Ctrl+F) and format on paste (Settings > Editor > Format on paste): only the touched
//! lines are formatted, by the extension host's range formatter (Prettier) when there is one, else by the
//! language server's range formatting. Nothing else in the file changes.

use std::time::Duration;

use exthost_bridge::TextEdit as BridgeEdit;
use gpui_component::input::Paste;
use vscode_exthost::features::formatting::{Position as HostPosition, Range as HostRange};

use super::*;

actions!(editor_pane, [FormatSelection]);

/// A paste lands in the editor before this runs, so the pasted range is known.
const AFTER_PASTE: Duration = Duration::from_millis(40);

/// Lines `first..=last` as the range a VS Code range formatter is given: from the first line's start to the start
/// of the line after the last (the host clamps it at the end of the file).
pub(crate) fn host_line_range(first: u32, last: u32) -> HostRange {
    HostRange { start: HostPosition { line: first, character: 0 }, end: HostPosition { line: last + 1, character: 0 } }
}

/// The 0-based first and last line a byte range touches; a range ending at a line start leaves that line out.
pub(crate) fn touched_lines(text: &str, range: std::ops::Range<usize>) -> (u32, u32) {
    let line_of = |offset: usize| text[..offset.min(text.len())].matches('\n').count() as u32;
    let first = line_of(range.start);
    let mut last = line_of(range.end);
    if range.end > range.start && text[..range.end.min(text.len())].ends_with('\n') && last > first {
        last -= 1;
    }
    (first, last)
}

fn lsp_to_bridge(edit: &lsp_types::TextEdit) -> BridgeEdit {
    BridgeEdit {
        start_line: edit.range.start.line,
        start_character: edit.range.start.character,
        end_line: edit.range.end.line,
        end_character: edit.range.end.character,
        new_text: edit.new_text.clone(),
    }
}

impl EditorPane {
    /// Ctrl+K Ctrl+F: the selected lines, or the caret's line when nothing is selected.
    pub(crate) fn format_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(file) = self.files.get(self.active).filter(|file| !file.read_only && !file.large_readonly) else { return };
        let state = file.editor.read(cx);
        let range = state.selected_range();
        let (first, last) = touched_lines(&state.value(), range.start.min(range.end)..range.start.max(range.end));
        let editor_id = file.editor.entity_id();
        self.format_lines(editor_id, first, last, window, cx);
    }

    fn format_lines(&mut self, editor_id: EntityId, first: u32, last: u32, window: &mut Window, cx: &mut Context<Self>) {
        if !self.format_via_host(editor_id, FormatPurpose::Lines(first, last), window, cx) {
            self.format_lines_with_server(editor_id, first, last, window, cx);
        }
    }

    /// The language server's `textDocument/rangeFormatting`, when the file has a server.
    pub(crate) fn format_lines_with_server(&mut self, editor_id: EntityId, first: u32, last: u32, window: &mut Window, cx: &mut Context<Self>) {
        let Some(file) = self.files.iter().find(|file| file.editor.entity_id() == editor_id) else { return };
        let Some(client) = file.server.as_ref().map(|server| server.client.clone()).filter(|client| client.is_alive()) else { return };
        let (path, text) = (file.path.clone(), file.editor.read(cx).value().to_string());
        let tab_size = self.tab_size as u32;
        let range = lsp_types::Range::new(Position::new(first, 0), Position::new(last + 1, 0));
        cx.spawn_in(window, async move |this, cx| {
            let sent_text = text.clone();
            let edits = cx
                .background_executor()
                .spawn(async move {
                    client.sync_document(&path, &sent_text);
                    client.format_range(&path, range, tab_size, true)
                })
                .await;
            this.update_in(cx, |pane, window, cx| {
                let still_same = pane.files.iter().find(|file| file.editor.entity_id() == editor_id).is_some_and(|file| file.editor.read(cx).value().as_ref() == text.as_str());
                match edits {
                    Ok(edits) if still_same && !edits.is_empty() => {
                        let bridge: Vec<BridgeEdit> = edits.iter().map(lsp_to_bridge).collect();
                        pane.apply_host_edits(editor_id, &bridge, window, cx);
                    }
                    Ok(_) => {}
                    Err(message) => {
                        pane.notice = Some(message);
                        cx.notify();
                    }
                }
            })
            .ok();
        })
        .detach();
    }

    /// Before a paste: remember where it starts, and format the pasted lines once it has landed.
    pub(crate) fn format_after_paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        if !self.options.format_on_paste {
            return;
        }
        let Some(file) = self.files.get(self.active).filter(|file| !file.read_only && !file.large_readonly && !file.heavy) else { return };
        let editor_id = file.editor.entity_id();
        let range = file.editor.read(cx).selected_range();
        let start = range.start.min(range.end);
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(AFTER_PASTE).await;
            this.update_in(cx, |pane, window, cx| {
                let Some(file) = pane.files.iter().find(|file| file.editor.entity_id() == editor_id) else { return };
                let state = file.editor.read(cx);
                let end = state.cursor();
                if end <= start {
                    return;
                }
                let (first, last) = touched_lines(&state.value(), start..end);
                pane.format_lines(editor_id, first, last, window, cx);
            })
            .ok();
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn touched_lines_leave_out_a_line_the_range_only_reaches() {
        let text = "a\nbb\nccc\n";
        assert_eq!(touched_lines(text, 2..4), (1, 1));
        assert_eq!(touched_lines(text, 0..5), (0, 1));
        assert_eq!(touched_lines(text, 3..3), (1, 1));
        let range = host_line_range(1, 1);
        assert_eq!((range.start.line, range.end.line, range.end.character), (1, 2, 0));
    }
}
