use crate::rope_delta::LineIndex;
use similar::{DiffOp, TextDiff};

/// A formatter edit: UTF-16 range plus replacement text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextEdit {
    pub start_line: u32,
    pub start_character: u32,
    pub end_line: u32,
    pub end_character: u32,
    pub new_text: String,
}

/// A byte-range replacement. Apply a sorted list back-to-front.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ByteEdit {
    pub start: usize,
    pub end: usize,
    pub text: String,
}

/// Convert edits to byte ranges, shrink each to its changed span, sort, drop overlaps and no-ops.
pub fn minimal_byte_edits(text: &str, edits: &[TextEdit]) -> Vec<ByteEdit> {
    let line_index = LineIndex::new(text);
    let mut byte_edits: Vec<ByteEdit> = edits
        .iter()
        .map(|edit| {
            let start = line_index.byte_offset(text, edit.start_line, edit.start_character);
            let end = line_index.byte_offset(text, edit.end_line, edit.end_character);
            ByteEdit {
                start,
                end: end.max(start),
                text: edit.new_text.clone(),
            }
        })
        .collect();
    byte_edits.sort_by_key(|edit| (edit.start, edit.end));

    let mut result: Vec<ByteEdit> = Vec::new();
    let mut previous_end = 0;
    for edit in byte_edits {
        if edit.start < previous_end {
            continue;
        }
        previous_end = edit.end;
        result.extend(shrink_edit(text, &edit));
    }
    result
}

fn shrink_edit(text: &str, edit: &ByteEdit) -> Vec<ByteEdit> {
    let old = &text[edit.start..edit.end];
    let (prefix, suffix) = common_affixes(old, &edit.text);
    let old_middle = &old[prefix..old.len() - suffix];
    let new_middle = &edit.text[prefix..edit.text.len() - suffix];
    if old_middle.is_empty() && new_middle.is_empty() {
        return Vec::new();
    }
    let base = edit.start + prefix;
    if old_middle.contains('\n') && new_middle.contains('\n') {
        return diff_by_lines(old_middle, new_middle, base);
    }
    vec![ByteEdit {
        start: base,
        end: base + old_middle.len(),
        text: new_middle.to_string(),
    }]
}

fn diff_by_lines(old: &str, new: &str, base: usize) -> Vec<ByteEdit> {
    let old_starts = line_byte_starts(old);
    let new_starts = line_byte_starts(new);
    let diff = TextDiff::from_lines(old, new);
    let mut edits = Vec::new();
    for op in diff.ops() {
        if matches!(op, DiffOp::Equal { .. }) {
            continue;
        }
        let old_range = op.old_range();
        let new_range = op.new_range();
        let old_part = &old[old_starts[old_range.start]..old_starts[old_range.end]];
        let new_part = &new[new_starts[new_range.start]..new_starts[new_range.end]];
        let (prefix, suffix) = common_affixes(old_part, new_part);
        let old_core = &old_part[prefix..old_part.len() - suffix];
        let new_core = &new_part[prefix..new_part.len() - suffix];
        if old_core.is_empty() && new_core.is_empty() {
            continue;
        }
        let start = base + old_starts[old_range.start] + prefix;
        edits.push(ByteEdit {
            start,
            end: start + old_core.len(),
            text: new_core.to_string(),
        });
    }
    edits
}

fn line_byte_starts(text: &str) -> Vec<usize> {
    let mut starts = vec![0];
    let mut total = 0;
    for line in text.split_inclusive('\n') {
        total += line.len();
        starts.push(total);
    }
    starts
}

/// Lengths in bytes of the shared prefix and suffix, on char boundaries, never overlapping.
fn common_affixes(old: &str, new: &str) -> (usize, usize) {
    let prefix = old
        .char_indices()
        .zip(new.chars())
        .take_while(|((_, old_char), new_char)| old_char == new_char)
        .last()
        .map(|((index, character), _)| index + character.len_utf8())
        .unwrap_or(0);
    let old_rest = &old[prefix..];
    let new_rest = &new[prefix..];
    let suffix = old_rest
        .chars()
        .rev()
        .zip(new_rest.chars().rev())
        .take_while(|(old_char, new_char)| old_char == new_char)
        .map(|(character, _)| character.len_utf8())
        .sum();
    (prefix, suffix)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(text: &str, edits: &[ByteEdit]) -> String {
        let mut result = text.to_string();
        for edit in edits.iter().rev() {
            result.replace_range(edit.start..edit.end, &edit.text);
        }
        result
    }

    fn whole_document(text: &str, new_text: &str) -> TextEdit {
        let lines: Vec<&str> = text.split('\n').collect();
        TextEdit {
            start_line: 0,
            start_character: 0,
            end_line: (lines.len() - 1) as u32,
            end_character: lines.last().unwrap().encode_utf16().count() as u32,
            new_text: new_text.to_string(),
        }
    }

    #[test]
    fn whole_document_with_one_changed_line_is_one_small_edit() {
        let old = "one\ntwo\nthree\nfour\n";
        let new = "one\ntwo\nTHREE\nfour\n";
        let edits = minimal_byte_edits(old, &[whole_document(old, new)]);
        assert_eq!(edits.len(), 1);
        assert!(edits[0].end - edits[0].start <= 5);
        assert_eq!(apply(old, &edits), new);
    }

    #[test]
    fn two_far_apart_changes_stay_two_edits() {
        let old = "a\nb\nc\nd\ne\nf\ng\n";
        let new = "A\nb\nc\nd\ne\nf\nG\n";
        let edits = minimal_byte_edits(old, &[whole_document(old, new)]);
        assert_eq!(edits.len(), 2);
        assert_eq!(apply(old, &edits), new);
    }

    #[test]
    fn identical_text_gives_no_edits() {
        let old = "same\ntext";
        assert!(minimal_byte_edits(old, &[whole_document(old, old)]).is_empty());
    }

    #[test]
    fn emoji_prefix_uses_utf16_columns() {
        let old = "😀 x = 1";
        let edit = TextEdit {
            start_line: 0,
            start_character: 3,
            end_line: 0,
            end_character: 8,
            new_text: "x = 2".into(),
        };
        let edits = minimal_byte_edits(old, &[edit]);
        assert_eq!(apply(old, &edits), "😀 x = 2");
        assert_eq!(edits.len(), 1);
        assert_eq!(edits[0].end - edits[0].start, 1);
    }

    #[test]
    fn crlf_document() {
        let old = "a\r\nb\r\nc";
        let new = "a\r\nB\r\nc";
        let edits = minimal_byte_edits(old, &[whole_document(old, new)]);
        assert_eq!(apply(old, &edits), new);
    }

    #[test]
    fn empty_document_insert() {
        let edit = TextEdit {
            start_line: 0,
            start_character: 0,
            end_line: 0,
            end_character: 0,
            new_text: "hi\n".into(),
        };
        let edits = minimal_byte_edits("", &[edit]);
        assert_eq!(apply("", &edits), "hi\n");
    }

    #[test]
    fn edits_are_sorted_and_overlaps_dropped() {
        let old = "abcdef";
        let make = |start, end, text: &str| TextEdit {
            start_line: 0,
            start_character: start,
            end_line: 0,
            end_character: end,
            new_text: text.into(),
        };
        let edits = minimal_byte_edits(old, &[make(4, 5, "X"), make(0, 1, "Y"), make(0, 3, "Z")]);
        assert_eq!(edits[0].start, 0);
        assert!(edits.windows(2).all(|pair| pair[0].end <= pair[1].start));
    }
}
