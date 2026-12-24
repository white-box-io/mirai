//! `MainThreadBulkEdits.$tryApplyWorkspaceEdit`: the edit an extension asks for, read into plain operations, and
//! text edits applied to a file's text. The window applies them (open files through the editor, others on disk).

use std::path::PathBuf;

use serde_json::Value;

/// A replacement in VS Code's coordinates: 1-based lines and columns, columns in UTF-16 units.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextEdit {
    pub start_line: usize,
    pub start_column: usize,
    pub end_line: usize,
    pub end_column: usize,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditOp {
    /// The edits of one file, in the order given.
    Text { path: PathBuf, edits: Vec<TextEdit> },
    Create { path: PathBuf, overwrite: bool, ignore_if_exists: bool },
    Delete { path: PathBuf, recursive: bool, ignore_if_not_exists: bool },
    Rename { old_path: PathBuf, new_path: PathBuf, overwrite: bool, ignore_if_exists: bool },
}

/// A `file:` uri's path on disk (`/c:/a/b.js` -> `c:/a/b.js`); None for other schemes.
pub fn uri_path(uri: &Value) -> Option<PathBuf> {
    if uri["scheme"].as_str()? != "file" {
        return None;
    }
    let path = uri["path"].as_str()?;
    let bytes = path.as_bytes();
    let drive = bytes.len() >= 3 && bytes[0] == b'/' && bytes[1].is_ascii_alphabetic() && bytes[2] == b':';
    Some(PathBuf::from(if drive { &path[1..] } else { path }))
}

fn number(value: &Value, key: &str) -> usize {
    value[key].as_u64().unwrap_or(1) as usize
}

fn text_edit(edit: &Value) -> TextEdit {
    let range = &edit["range"];
    TextEdit {
        start_line: number(range, "startLineNumber"),
        start_column: number(range, "startColumn"),
        end_line: number(range, "endLineNumber"),
        end_column: number(range, "endColumn"),
        text: edit["text"].as_str().unwrap_or_default().to_owned(),
    }
}

pub fn parse_workspace_edit(dto: &Value) -> Vec<EditOp> {
    let mut operations: Vec<EditOp> = Vec::new();
    for edit in dto["edits"].as_array().into_iter().flatten() {
        let options = &edit["options"];
        let flag = |key: &str| options[key] == true;
        if edit.get("textEdit").is_some() {
            let Some(path) = uri_path(&edit["resource"]) else { continue };
            let parsed = text_edit(&edit["textEdit"]);
            match operations.last_mut() {
                Some(EditOp::Text { path: last, edits }) if *last == path => edits.push(parsed),
                _ => operations.push(EditOp::Text { path, edits: vec![parsed] }),
            }
            continue;
        }
        match (uri_path(&edit["oldResource"]), uri_path(&edit["newResource"])) {
            (Some(old_path), Some(new_path)) => operations.push(EditOp::Rename { old_path, new_path, overwrite: flag("overwrite"), ignore_if_exists: flag("ignoreIfExists") }),
            (Some(path), None) => operations.push(EditOp::Delete { path, recursive: flag("recursive"), ignore_if_not_exists: flag("ignoreIfNotExists") }),
            (None, Some(path)) => operations.push(EditOp::Create { path, overwrite: flag("overwrite"), ignore_if_exists: flag("ignoreIfExists") }),
            (None, None) => {}
        }
    }
    operations
}

/// The byte offset of a 1-based line and UTF-16 column; past the end clamps to the line's end (before its break).
fn byte_offset(text: &str, line: usize, column: usize) -> usize {
    let mut line_start = 0;
    for _ in 1..line.max(1) {
        match text[line_start..].find('\n') {
            Some(at) => line_start += at + 1,
            None => return text.len(),
        }
    }
    let rest = &text[line_start..];
    let line_end = rest.find('\n').map_or(rest.len(), |at| if at > 0 && rest.as_bytes()[at - 1] == b'\r' { at - 1 } else { at });
    let mut units = 0;
    for (index, ch) in rest[..line_end].char_indices() {
        if units >= column.saturating_sub(1) {
            return line_start + index;
        }
        units += ch.len_utf16();
    }
    line_start + line_end
}

/// Applies the edits, last first, so earlier positions stay valid (edits don't overlap in a workspace edit).
pub fn apply_text_edits(text: &str, edits: &[TextEdit]) -> String {
    let mut ordered: Vec<&TextEdit> = edits.iter().collect();
    ordered.sort_by_key(|edit| (edit.start_line, edit.start_column));
    let mut result = text.to_owned();
    for edit in ordered.into_iter().rev() {
        let start = byte_offset(&result, edit.start_line, edit.start_column);
        let end = byte_offset(&result, edit.end_line, edit.end_column).max(start);
        result.replace_range(start..end, &edit.text);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn edit(start: (usize, usize), end: (usize, usize), text: &str) -> TextEdit {
        TextEdit { start_line: start.0, start_column: start.1, end_line: end.0, end_column: end.1, text: text.into() }
    }

    #[test]
    fn replaces_inside_one_line_and_across_lines() {
        assert_eq!(apply_text_edits("let a = 1;\n", &[edit((1, 5), (1, 6), "b")]), "let b = 1;\n");
        assert_eq!(apply_text_edits("ab\ncd\nef\n", &[edit((1, 2), (3, 2), "X")]), "aXf\n");
    }

    #[test]
    fn several_edits_in_one_line_apply_from_the_end() {
        assert_eq!(apply_text_edits("a b c", &[edit((1, 1), (1, 2), "x"), edit((1, 5), (1, 6), "z")]), "x b z");
    }

    #[test]
    fn keeps_crlf_and_inserts_at_the_end() {
        assert_eq!(apply_text_edits("a\r\nb\r\n", &[edit((1, 2), (1, 2), "!")]), "a!\r\nb\r\n");
        assert_eq!(apply_text_edits("a\n", &[edit((2, 1), (2, 1), "end")]), "a\nend");
    }

    #[test]
    fn columns_count_utf16_units() {
        // The emoji is two UTF-16 units, so column 4 is right after it.
        assert_eq!(apply_text_edits("a😀b", &[edit((1, 4), (1, 5), "c")]), "a😀c");
    }

    #[test]
    fn reads_text_and_file_edits_grouped_per_file() {
        let file = |path: &str| json!({ "scheme": "file", "path": path });
        let range = json!({ "startLineNumber": 1, "startColumn": 1, "endLineNumber": 1, "endColumn": 1 });
        let dto = json!({ "edits": [
            { "resource": file("/c:/p/a.js"), "textEdit": { "range": range, "text": "x" } },
            { "resource": file("/c:/p/a.js"), "textEdit": { "range": range, "text": "y" } },
            { "newResource": file("/c:/p/new.js"), "options": { "ignoreIfExists": true } },
            { "oldResource": file("/c:/p/old.js"), "newResource": file("/c:/p/moved.js") },
            { "oldResource": file("/c:/p/gone.js") },
            { "resource": { "scheme": "untitled", "path": "x" }, "textEdit": { "range": range, "text": "z" } },
        ] });
        let ops = parse_workspace_edit(&dto);
        assert_eq!(ops.len(), 4);
        assert!(matches!(&ops[0], EditOp::Text { path, edits } if path == &PathBuf::from("c:/p/a.js") && edits.len() == 2));
        assert!(matches!(&ops[1], EditOp::Create { ignore_if_exists: true, .. }));
        assert!(matches!(&ops[2], EditOp::Rename { .. }));
        assert!(matches!(&ops[3], EditOp::Delete { .. }));
    }
}
