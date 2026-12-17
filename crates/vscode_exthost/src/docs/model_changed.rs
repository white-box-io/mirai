//! `ExtHostDocuments.$acceptModelChanged`: an edit as VS Code's `IModelContentChangedEvent`, with 1-based UTF-16
//! line and column numbers and UTF-16 offsets.

use super::json::{write_bool, write_number, write_string};
use super::uri::DocUri;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelChange {
    pub start_line: u32,
    pub start_column: u32,
    pub end_line: u32,
    pub end_column: u32,
    /// UTF-16 offset of the range start, and the UTF-16 length of the range, in the text before the change.
    pub range_offset: u32,
    pub range_length: u32,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangeEvent {
    pub version_id: u64,
    pub is_undoing: bool,
    pub is_redoing: bool,
    pub changes: Vec<ModelChange>,
}

fn utf16_length(text: &str) -> usize {
    text.chars().map(char::len_utf16).sum()
}

/// The byte index of UTF-16 offset `offset`; none when it falls inside a surrogate pair or past the end.
fn byte_index_of_utf16(text: &str, offset: usize) -> Option<usize> {
    let mut units = 0;
    for (index, character) in text.char_indices() {
        if units == offset {
            return Some(index);
        }
        units += character.len_utf16();
        if units > offset {
            return None;
        }
    }
    (units == offset).then_some(text.len())
}

/// One change equal to `first` followed by `second`, when `second` only touches the text `first` inserted.
/// Typing a word is a chain of such changes.
pub fn compose(first: &ModelChange, second: &ModelChange) -> Option<ModelChange> {
    let start = second.range_offset.checked_sub(first.range_offset)? as usize;
    let end = start + second.range_length as usize;
    if end > utf16_length(&first.text) {
        return None;
    }
    let (start_byte, end_byte) = (byte_index_of_utf16(&first.text, start)?, byte_index_of_utf16(&first.text, end)?);
    let mut text = String::with_capacity(first.text.len() + second.text.len());
    text.push_str(&first.text[..start_byte]);
    text.push_str(&second.text);
    text.push_str(&first.text[end_byte..]);
    Some(ModelChange { text, ..first.clone() })
}

/// Folds `next` into `last` when both are single changes that compose; gives `next` back otherwise.
pub fn merge_event(last: &mut ChangeEvent, next: ChangeEvent) -> Result<(), ChangeEvent> {
    let same_kind = last.is_undoing == next.is_undoing && last.is_redoing == next.is_redoing;
    let merged = match (&last.changes[..], &next.changes[..]) {
        (&[ref first], &[ref second]) if same_kind => compose(first, second),
        _ => None,
    };
    match merged {
        Some(change) => {
            last.changes = vec![change];
            last.version_id = next.version_id;
            Ok(())
        }
        None => Err(next),
    }
}

/// The argument array `[uri, event, isDirty]`.
pub fn encode_model_changed(out: &mut Vec<u8>, uri: &DocUri, event: &ChangeEvent, eol: &str, is_dirty: bool) {
    out.push(b'[');
    uri.write_json(out);
    out.extend_from_slice(b",{\"changes\":[");
    for (index, change) in event.changes.iter().enumerate() {
        if index > 0 {
            out.push(b',');
        }
        write_change(out, change);
    }
    out.extend_from_slice(b"],\"eol\":");
    write_string(out, eol);
    out.extend_from_slice(b",\"versionId\":");
    write_number(out, event.version_id);
    out.extend_from_slice(b",\"isUndoing\":");
    write_bool(out, event.is_undoing);
    out.extend_from_slice(b",\"isRedoing\":");
    write_bool(out, event.is_redoing);
    out.extend_from_slice(b",\"isFlush\":false,\"isEolChange\":false},");
    write_bool(out, is_dirty);
    out.push(b']');
}

fn write_change(out: &mut Vec<u8>, change: &ModelChange) {
    out.extend_from_slice(b"{\"range\":{\"startLineNumber\":");
    write_number(out, change.start_line);
    out.extend_from_slice(b",\"startColumn\":");
    write_number(out, change.start_column);
    out.extend_from_slice(b",\"endLineNumber\":");
    write_number(out, change.end_line);
    out.extend_from_slice(b",\"endColumn\":");
    write_number(out, change.end_column);
    out.extend_from_slice(b"},\"rangeOffset\":");
    write_number(out, change.range_offset);
    out.extend_from_slice(b",\"rangeLength\":");
    write_number(out, change.range_length);
    out.extend_from_slice(b",\"text\":");
    write_string(out, &change.text);
    out.push(b'}');
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn insertion(offset: u32, text: &str, version_id: u64) -> ChangeEvent {
        let column = offset + 1;
        let change = ModelChange { start_line: 1, start_column: column, end_line: 1, end_column: column, range_offset: offset, range_length: 0, text: text.into() };
        ChangeEvent { version_id, is_undoing: false, is_redoing: false, changes: vec![change] }
    }

    fn deletion(offset: u32, length: u32, version_id: u64) -> ChangeEvent {
        let change = ModelChange { start_line: 1, start_column: offset + 1, end_line: 1, end_column: offset + 1 + length, range_offset: offset, range_length: length, text: String::new() };
        ChangeEvent { version_id, is_undoing: false, is_redoing: false, changes: vec![change] }
    }

    #[test]
    fn typing_merges_into_one_insertion() {
        let mut last = insertion(10, "a", 5);
        merge_event(&mut last, insertion(11, "b", 6)).unwrap();
        merge_event(&mut last, insertion(12, "c", 7)).unwrap();
        assert_eq!(last.version_id, 7);
        assert_eq!(last.changes.len(), 1);
        assert_eq!(last.changes[0].text, "abc");
        assert_eq!((last.changes[0].range_offset, last.changes[0].range_length), (10, 0));
    }

    #[test]
    fn backspace_inside_inserted_text_shrinks_it() {
        let mut last = insertion(10, "ab", 5);
        merge_event(&mut last, deletion(11, 1, 6)).unwrap();
        assert_eq!(last.changes[0].text, "a");
    }

    #[test]
    fn edits_elsewhere_stay_separate() {
        let mut last = insertion(10, "a", 5);
        let rejected = merge_event(&mut last, insertion(40, "b", 6)).unwrap_err();
        assert_eq!(rejected.version_id, 6);
        assert_eq!(last.changes[0].text, "a");
        assert!(merge_event(&mut last, deletion(9, 1, 6)).is_err());
    }

    #[test]
    fn a_surrogate_pair_is_never_split() {
        let mut last = insertion(0, "😀", 1);
        assert!(merge_event(&mut last, insertion(1, "x", 2)).is_err());
        merge_event(&mut last, insertion(2, "x", 2)).unwrap();
        assert_eq!(last.changes[0].text, "😀x");
    }

    #[test]
    fn encodes_the_known_json() {
        let mut out = Vec::new();
        encode_model_changed(&mut out, &DocUri::file("/a.js"), &insertion(0, "x\"", 3), "\n", true);
        let expected = r#"[{"$mid":1,"scheme":"file","authority":"","path":"/a.js","query":"","fragment":""},{"changes":[{"range":{"startLineNumber":1,"startColumn":1,"endLineNumber":1,"endColumn":1},"rangeOffset":0,"rangeLength":0,"text":"x\""}],"eol":"\n","versionId":3,"isUndoing":false,"isRedoing":false,"isFlush":false,"isEolChange":false},true]"#;
        assert_eq!(String::from_utf8(out).unwrap(), expected);
    }
}
