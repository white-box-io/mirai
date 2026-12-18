//! Language server text edits on plain text: LSP positions (UTF-16 columns) and workspace edits.

use gpui_component::input::{Rope, RopeExt as _};
use lsp_client::uri_to_path;
use lsp_types::{DocumentChangeOperation, DocumentChanges, OneOf, Position, TextEdit, WorkspaceEdit};
use std::path::PathBuf;

/// All edits one file gets from a workspace edit.
pub struct FileEdit {
    pub path: PathBuf,
    pub edits: Vec<TextEdit>,
}

/// The per-file edits of a workspace edit, sorted by path. Resource operations (create, rename, delete) are not supported.
pub fn file_edits(workspace_edit: &WorkspaceEdit) -> Vec<FileEdit> {
    let mut files: Vec<FileEdit> = Vec::new();
    let mut add = |uri: &str, edits: Vec<TextEdit>| {
        let Some(path) = uri_to_path(uri) else { return };
        match files.iter_mut().find(|file| file.path == path) {
            Some(file) => file.edits.extend(edits),
            None => files.push(FileEdit { path, edits }),
        }
    };
    if workspace_edit.document_changes.is_some() {
        for document_edit in document_edits(workspace_edit) {
            let edits = document_edit.edits.iter().map(plain_edit).collect();
            add(document_edit.text_document.uri.as_str(), edits);
        }
    } else {
        for (uri, edits) in workspace_edit.changes.iter().flatten() {
            add(uri.as_str(), edits.clone());
        }
    }
    files.sort_by(|first, second| first.path.cmp(&second.path));
    files
}

fn document_edits(workspace_edit: &WorkspaceEdit) -> Vec<&lsp_types::TextDocumentEdit> {
    match &workspace_edit.document_changes {
        Some(DocumentChanges::Edits(edits)) => edits.iter().collect(),
        Some(DocumentChanges::Operations(operations)) => operations
            .iter()
            .filter_map(|operation| match operation {
                DocumentChangeOperation::Edit(edit) => Some(edit),
                DocumentChangeOperation::Op(_) => None,
            })
            .collect(),
        None => Vec::new(),
    }
}

fn plain_edit(edit: &OneOf<TextEdit, lsp_types::AnnotatedTextEdit>) -> TextEdit {
    match edit {
        OneOf::Left(edit) => edit.clone(),
        OneOf::Right(annotated) => annotated.text_edit.clone(),
    }
}

/// Byte offset of an LSP position; a line or column past the end stops at the end of the line or text.
pub fn position_to_offset(text: &str, position: Position) -> usize {
    offset_in_lines(text, &line_start_offsets(text), position)
}

/// An LSP position (UTF-16 column) as the editor's position, whose column counts characters.
#[cfg(test)]
pub fn lsp_to_editor_position(text: &str, position: Position) -> Position {
    let offset = position_to_offset(text, position);
    let line_start = text[..offset].rfind('\n').map_or(0, |newline| newline + 1);
    Position::new(position.line.min(text[..offset].matches('\n').count() as u32), text[line_start..offset].chars().count() as u32)
}

/// The LSP position (UTF-16 column) of a byte offset.
pub fn offset_to_position(text: &str, offset: usize) -> Position {
    let before = &text[..offset.min(text.len())];
    let line = before.matches('\n').count();
    let line_start = before.rfind('\n').map_or(0, |newline| newline + 1);
    let column = before[line_start..].encode_utf16().count();
    Position::new(line as u32, column as u32)
}

/// The LSP position (UTF-16 column) of a byte offset, read from a rope without copying the whole text.
pub fn offset_to_position_rope(text: &Rope, offset: usize) -> Position {
    let point = text.offset_to_point(offset.min(text.len()));
    let line = text.slice_line(point.row);
    let byte_in_line = point.column.min(line.len());
    let column: usize = line.slice(..byte_in_line).chars().map(char::len_utf16).sum();
    Position::new(point.row as u32, column as u32)
}

/// An LSP position as the editor's character-column position, read from a rope.
pub fn lsp_to_editor_position_rope(text: &Rope, position: Position) -> Position {
    let offset = position_to_offset_rope(text, position);
    let point = text.offset_to_point(offset);
    let line = text.slice_line(point.row);
    let column = line.slice(..point.column.min(line.len())).chars().count();
    Position::new(point.row as u32, column as u32)
}

/// Byte offset of an LSP position in a rope; clamped like `position_to_offset`.
pub fn position_to_offset_rope(text: &Rope, position: Position) -> usize {
    let line = position.line as usize;
    if line >= text.lines_len() {
        return text.len();
    }
    let line_start = text.line_start_offset(line);
    let line_text = text.slice_line(line).to_string();
    let content = line_text.trim_end_matches('\r');
    let mut units = 0;
    for (index, character) in content.char_indices() {
        if units >= position.character {
            return line_start + index;
        }
        units += character.len_utf16() as u32;
    }
    line_start + content.len()
}

/// Applies the edits to `text`. Edits are positions in the original text, so they are applied from the end.
/// An edit that overlaps the one before it is skipped; inserts at one spot keep their order.
pub fn apply_text_edits(text: &str, edits: &[TextEdit]) -> String {
    let line_starts = line_start_offsets(text);
    let mut ranges: Vec<(usize, usize, &str)> = edits
        .iter()
        .map(|edit| {
            let start = offset_in_lines(text, &line_starts, edit.range.start);
            let end = offset_in_lines(text, &line_starts, edit.range.end).max(start);
            (start, end, edit.new_text.as_str())
        })
        .collect();
    ranges.sort_by_key(|(start, end, _)| (*start, *end));
    let mut result = String::with_capacity(text.len());
    let mut copied_until = 0;
    for (start, end, new_text) in ranges {
        if start < copied_until {
            continue;
        }
        result.push_str(&text[copied_until..start]);
        result.push_str(new_text);
        copied_until = end;
    }
    result.push_str(&text[copied_until..]);
    result
}

/// What Ctrl+D adds: (insert at, text, selection after). A selection inside one line is copied right after itself.
/// Otherwise the whole lines it touches (or the cursor's line) are copied below, and the selection moves onto the copy.
pub fn duplicate(text: &str, selection: std::ops::Range<usize>) -> (usize, String, std::ops::Range<usize>) {
    let (start, end) = (selection.start.min(text.len()), selection.end.min(text.len()));
    if start != end && !text[start..end].contains('\n') {
        let copy = text[start..end].to_string();
        return (end, copy.clone(), end..end + copy.len());
    }
    let line_start = text[..start].rfind('\n').map_or(0, |newline| newline + 1);
    let last_line_end = if end > start && text[..end].ends_with('\n') { end - 1 } else { end };
    let mut line_end = text[last_line_end..].find('\n').map_or(text.len(), |newline| last_line_end + newline);
    let crlf = text[..line_end].ends_with('\r');
    if crlf {
        line_end -= 1;
    }
    let newline = if crlf { "\r\n" } else { "\n" };
    let copy = format!("{newline}{}", &text[line_start..line_end]);
    let shift = copy.len();
    (line_end, copy, start + shift..end + shift)
}

fn line_start_offsets(text: &str) -> Vec<usize> {
    std::iter::once(0).chain(text.match_indices('\n').map(|(newline, _)| newline + 1)).collect()
}

fn offset_in_lines(text: &str, line_starts: &[usize], position: Position) -> usize {
    let Some(&line_start) = line_starts.get(position.line as usize) else { return text.len() };
    let rest = &text[line_start..];
    let line = rest[..rest.find('\n').unwrap_or(rest.len())].trim_end_matches('\r');
    let mut units = 0;
    for (index, character) in line.char_indices() {
        if units >= position.character {
            return line_start + index;
        }
        units += character.len_utf16() as u32;
    }
    line_start + line.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use lsp_types::Range;
    use std::collections::HashMap;

    fn edit(start: (u32, u32), end: (u32, u32), new_text: &str) -> TextEdit {
        TextEdit { range: Range::new(Position::new(start.0, start.1), Position::new(end.0, end.1)), new_text: new_text.to_string() }
    }

    #[test]
    fn positions_count_utf16_units() {
        let text = "ab\nc😀d\n";
        assert_eq!(position_to_offset(text, Position::new(1, 0)), 3);
        assert_eq!(position_to_offset(text, Position::new(1, 3)), 8);
        assert_eq!(offset_to_position(text, 8), Position::new(1, 3));
        assert_eq!(offset_to_position(text, 0), Position::new(0, 0));
    }

    #[test]
    fn lsp_columns_become_character_columns() {
        let text = "c😀d\n";
        assert_eq!(lsp_to_editor_position(text, Position::new(0, 3)), Position::new(0, 2));
        assert_eq!(lsp_to_editor_position(text, Position::new(0, 99)), Position::new(0, 3));
    }

    #[test]
    fn positions_past_the_end_are_clamped() {
        let text = "ab\r\ncd";
        assert_eq!(position_to_offset(text, Position::new(0, 99)), 2);
        assert_eq!(position_to_offset(text, Position::new(1, 99)), 6);
        assert_eq!(position_to_offset(text, Position::new(9, 0)), 6);
    }

    #[test]
    fn rope_positions_match_string_positions() {
        let text = "ab\nc😀d\r\nend\n";
        let rope = Rope::from(text);
        for offset in [0, 3, 4, 8, 11, 13, 17] {
            assert_eq!(offset_to_position_rope(&rope, offset), offset_to_position(text, offset), "offset {offset}");
        }
        for (line, character) in [(0, 0), (0, 2), (0, 99), (1, 0), (1, 3), (1, 99), (2, 2), (9, 0)] {
            let position = Position::new(line, character);
            assert_eq!(position_to_offset_rope(&rope, position), position_to_offset(text, position), "{position:?}");
            assert_eq!(lsp_to_editor_position_rope(&rope, position), lsp_to_editor_position(text, position), "{position:?}");
        }
    }

    #[test]
    fn edits_apply_from_the_end() {
        let text = "let foo = foo + 1;\nfoo();\n";
        let edits = [edit((0, 4), (0, 7), "bar"), edit((0, 10), (0, 13), "bar"), edit((1, 0), (1, 3), "bar")];
        assert_eq!(apply_text_edits(text, &edits), "let bar = bar + 1;\nbar();\n");
    }

    #[test]
    fn inserts_at_one_spot_keep_their_order() {
        let edits = [edit((0, 1), (0, 1), "X"), edit((0, 1), (0, 1), "Y")];
        assert_eq!(apply_text_edits("ab", &edits), "aXYb");
    }

    #[test]
    fn overlapping_edits_are_skipped_and_ranges_clamped() {
        let edits = [edit((0, 0), (0, 3), "X"), edit((0, 2), (0, 4), "Y"), edit((5, 0), (9, 9), "!")];
        assert_eq!(apply_text_edits("abcdef", &edits), "Xdef!");
    }

    #[test]
    fn duplicate_copies_the_line_or_the_selection() {
        assert_eq!(duplicate("ab\ncd\n", 4..4), (5, "\ncd".to_string(), 7..7));
        assert_eq!(duplicate("ab\r\ncd", 1..1), (2, "\r\nab".to_string(), 5..5));
        assert_eq!(duplicate("hello world", 0..5), (5, "hello".to_string(), 5..10));
        assert_eq!(duplicate("a\nb\nc", 0..3), (3, "\na\nb".to_string(), 4..7));
        assert_eq!(duplicate("a\nb\nc", 0..4), (3, "\na\nb".to_string(), 4..8));
    }

    #[test]
    fn document_changes_win_over_changes() {
        let uri: lsp_types::Uri = "file:///c%3A/p/a.rs".parse().unwrap();
        let versioned = lsp_types::OptionalVersionedTextDocumentIdentifier::new(uri.clone(), 1);
        let document_edit = lsp_types::TextDocumentEdit { text_document: versioned, edits: vec![OneOf::Left(edit((0, 0), (0, 1), "x"))] };
        let workspace_edit = WorkspaceEdit {
            changes: Some(HashMap::from([(uri, vec![edit((0, 0), (0, 1), "x")])])),
            document_changes: Some(DocumentChanges::Edits(vec![document_edit])),
            change_annotations: None,
        };
        let files = file_edits(&workspace_edit);
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].edits.len(), 1);
    }

    #[test]
    fn a_workspace_edit_groups_edits_per_file() {
        let uri: lsp_types::Uri = "file:///c%3A/p/a.rs".parse().unwrap();
        let other: lsp_types::Uri = "file:///c%3A/p/b.rs".parse().unwrap();
        let changes = HashMap::from([(uri, vec![edit((0, 0), (0, 1), "x")]), (other, vec![edit((0, 0), (0, 1), "y")])]);
        let files = file_edits(&WorkspaceEdit::new(changes));
        assert_eq!(files.len(), 2);
        assert!(files[0].path.ends_with("a.rs") && files[1].path.ends_with("b.rs"));
        assert_eq!(files[0].edits.len(), 1);
    }
}
