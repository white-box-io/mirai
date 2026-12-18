//! Pure helpers for the extension host link: file paths as host URIs, editor edits as host change events, host
//! formatter edits as one replacement of the editor text. No UI types here, so everything is unit tested.

use std::ops::Range;
use std::path::Path;

use exthost_bridge::{ByteEdit, LineIndex, content_change_rope};
use ropey::Rope;
use vscode_exthost::docs::model_changed::ModelChange;
use vscode_exthost::docs::uri::DocUri;

/// Languages whose files are sent to the host: the ones Prettier formats.
const HOST_LANGUAGES: [&str; 14] = [
    "javascript", "javascriptreact", "typescript", "typescriptreact", "json", "jsonc", "css", "scss", "less", "html", "markdown", "yaml", "vue", "graphql",
];

pub(crate) fn is_host_language(language_id: &str) -> bool {
    HOST_LANGUAGES.contains(&language_id)
}

/// The VS Code language id of a file, from its extension; the highlighter's name when the extension is unknown.
pub(crate) fn host_language_id(path: &Path) -> String {
    let extension = path.extension().map(|extension| extension.to_string_lossy().to_lowercase()).unwrap_or_default();
    let id = match extension.as_str() {
        "js" | "mjs" | "cjs" => "javascript",
        "jsx" => "javascriptreact",
        "ts" | "mts" | "cts" => "typescript",
        "tsx" => "typescriptreact",
        "json" => "json",
        "jsonc" => "jsonc",
        "css" => "css",
        "scss" => "scss",
        "less" => "less",
        "html" | "htm" => "html",
        "md" | "markdown" => "markdown",
        "yaml" | "yml" => "yaml",
        "vue" => "vue",
        "graphql" | "gql" => "graphql",
        _ => return crate::language::name_for(path).to_string(),
    };
    id.to_string()
}

/// `C:\proj\a b.js` becomes the URI path `/c:/proj/a b.js`.
pub(crate) fn doc_uri(path: &Path) -> DocUri {
    let text = path.to_string_lossy().replace('\\', "/");
    let mut rooted = if text.starts_with('/') { text } else { format!("/{text}") };
    let bytes = rooted.as_bytes();
    if bytes.len() > 2 && bytes[1].is_ascii_alphabetic() && bytes[2] == b':' {
        rooted[1..2].make_ascii_lowercase();
    }
    DocUri::file(&rooted)
}

/// The editor's copy of a document as the host should have it. Kept as a rope so a keystroke
/// does not copy the whole document; `new` builds the line index off the UI thread.
pub(crate) struct Snapshot {
    pub text: Rope,
    pub version_id: u64,
    line_index: LineIndex,
}

impl Snapshot {
    pub(crate) fn new(text: String, version_id: u64) -> Self {
        let line_index = LineIndex::new(&text);
        Self { text: Rope::from(text), version_id, line_index }
    }
}

/// Applies one editor edit to the snapshot and returns it as the host's change (1-based UTF-16 positions).
/// None when the edit does not fit the snapshot: the copies have drifted apart.
pub(crate) fn apply_edit(snapshot: &mut Snapshot, start: usize, old_end: usize, new_text: &str) -> Option<ModelChange> {
    if start > old_end || old_end > snapshot.text.len() {
        return None;
    }
    snapshot.text.try_slice(start..old_end).ok()?;
    let change = model_change(&snapshot.text, &snapshot.line_index, start, old_end, new_text);
    snapshot.line_index.apply_edit_rope(&snapshot.text, start, old_end, new_text);
    if start < old_end {
        snapshot.text.remove(start..old_end);
    }
    if !new_text.is_empty() {
        snapshot.text.insert(start, new_text);
    }
    snapshot.version_id += 1;
    Some(change)
}

fn model_change(old_text: &Rope, line_index: &LineIndex, start: usize, old_end: usize, new_text: &str) -> ModelChange {
    let change = content_change_rope(old_text, line_index, start, old_end, new_text);
    ModelChange {
        start_line: change.start_line + 1,
        start_column: change.start_character + 1,
        end_line: change.end_line + 1,
        end_column: change.end_character + 1,
        range_offset: change.range_offset,
        range_length: change.range_length,
        text: change.text,
    }
}

/// A formatter reply is only good for the text version it was asked about.
pub(crate) fn reply_is_current(requested_version: u64, current_version: Option<u64>) -> bool {
    current_version == Some(requested_version)
}

/// Applies sorted, non-overlapping edits from the last to the first, so earlier offsets stay valid.
pub(crate) fn apply_byte_edits(text: &str, edits: &[ByteEdit]) -> String {
    let mut result = text.to_string();
    for edit in edits.iter().rev() {
        result.replace_range(edit.start..edit.end, &edit.text);
    }
    result
}

/// The edits as one replacement: the range from the first edit's start to the last edit's end, and its new text.
/// The editor applies it as a single undo step.
pub(crate) fn single_replacement(text: &str, edits: &[ByteEdit]) -> Option<(Range<usize>, String)> {
    let start = edits.first()?.start;
    let end = edits.last()?.end;
    let shifted: Vec<ByteEdit> = edits.iter().map(|edit| ByteEdit { start: edit.start - start, end: edit.end - start, text: edit.text.clone() }).collect();
    Some((start..end, apply_byte_edits(&text[start..end], &shifted)))
}

/// Where an offset of the old text lands in the edited text. An offset inside a replaced span moves to its end.
pub(crate) fn map_offset(offset: usize, edits: &[ByteEdit]) -> usize {
    let mut shift: isize = 0;
    for edit in edits {
        if edit.end <= offset {
            shift += edit.text.len() as isize - (edit.end - edit.start) as isize;
        } else if edit.start < offset {
            return (edit.start as isize + shift) as usize + edit.text.len();
        } else {
            break;
        }
    }
    (offset as isize + shift) as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edit(start: usize, end: usize, text: &str) -> ByteEdit {
        ByteEdit { start, end, text: text.to_string() }
    }

    #[test]
    fn windows_paths_become_lower_drive_uris() {
        assert_eq!(doc_uri(Path::new(r"C:\proj\a b.js")).key(), "file:///c:/proj/a b.js");
        assert_eq!(doc_uri(Path::new("/home/me/a.js")).key(), "file:///home/me/a.js");
    }

    #[test]
    fn language_ids_follow_the_extension() {
        assert_eq!(host_language_id(Path::new("a.tsx")), "typescriptreact");
        assert_eq!(host_language_id(Path::new("a.yml")), "yaml");
        assert!(is_host_language("css"));
        assert!(!is_host_language("rust"));
    }

    #[test]
    fn an_edit_becomes_a_one_based_utf16_change() {
        let mut snapshot = Snapshot::new("a😀b\nc".to_string(), 1);
        let change = apply_edit(&mut snapshot, 5, 5, "X").unwrap();
        assert_eq!((change.start_line, change.start_column), (1, 4));
        assert_eq!((change.range_offset, change.range_length), (3, 0));
        assert_eq!(snapshot.text.to_string(), "a😀Xb\nc");
        assert_eq!(snapshot.version_id, 2);
    }

    fn apply_and_check(snapshot: &mut Snapshot, expected: &mut String, start: usize, end: usize, text: &str) {
        assert!(apply_edit(snapshot, start, end, text).is_some());
        expected.replace_range(start..end, text);
        assert_eq!(snapshot.text.to_string(), *expected);
        assert_eq!(snapshot.line_index.line_count(), LineIndex::new(expected).line_count());
    }

    #[test]
    fn snapshot_after_edits_equals_the_editor_text() {
        let mut snapshot = Snapshot::new("abc\ndef".to_string(), 1);
        let mut expected = "abc\ndef".to_string();
        apply_and_check(&mut snapshot, &mut expected, 4, 4, "😀");
        apply_and_check(&mut snapshot, &mut expected, 8, 11, "xy");
        apply_and_check(&mut snapshot, &mut expected, 10, 10, "?");
        apply_and_check(&mut snapshot, &mut expected, 0, 4, ">");
        assert_eq!(expected, ">😀xy?");
        assert_eq!(snapshot.version_id, 5);
    }

    #[test]
    fn a_replacement_across_lines_has_its_utf16_length() {
        let mut snapshot = Snapshot::new("ab\ncd".to_string(), 4);
        let change = apply_edit(&mut snapshot, 1, 4, "").unwrap();
        assert_eq!((change.start_line, change.start_column, change.end_line, change.end_column), (1, 2, 2, 2));
        assert_eq!(change.range_length, 3);
        assert_eq!(snapshot.text.to_string(), "ad");
    }

    #[test]
    fn an_edit_outside_the_snapshot_is_refused() {
        let mut snapshot = Snapshot::new("ab".to_string(), 1);
        assert!(apply_edit(&mut snapshot, 1, 9, "x").is_none());
        let mut emoji = Snapshot::new("😀".to_string(), 1);
        assert!(apply_edit(&mut emoji, 1, 2, "x").is_none());
        assert_eq!((snapshot.text.to_string(), snapshot.version_id), ("ab".to_string(), 1));
    }

    #[test]
    fn edits_apply_back_to_front() {
        let edits = [edit(0, 1, "AAA"), edit(2, 3, ""), edit(4, 4, "!")];
        assert_eq!(apply_byte_edits("a-b-c", &edits), "AAA--!c");
    }

    #[test]
    fn one_replacement_covers_first_start_to_last_end() {
        let text = "const a=1;\nlet b  = 2;\n";
        let edits = [edit(7, 7, " "), edit(8, 8, " "), edit(15, 17, " ")];
        let (range, replacement) = single_replacement(text, &edits).unwrap();
        assert_eq!(range, 7..17);
        let mut rebuilt = text.to_string();
        rebuilt.replace_range(range, &replacement);
        assert_eq!(rebuilt, apply_byte_edits(text, &edits));
        assert!(single_replacement(text, &[]).is_none());
    }

    #[test]
    fn the_cursor_follows_edits_before_it() {
        let edits = [edit(0, 0, "  "), edit(10, 14, "x")];
        assert_eq!(map_offset(5, &edits), 7);
        assert_eq!(map_offset(12, &edits), 2 + 10 + 1);
        assert_eq!(map_offset(20, &edits), 20 + 2 - 3);
    }

    #[test]
    fn a_reply_for_an_older_version_is_dropped() {
        assert!(reply_is_current(3, Some(3)));
        assert!(!reply_is_current(3, Some(4)));
        assert!(!reply_is_current(3, None));
    }
}
