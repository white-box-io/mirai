use ropey::Rope;

/// A VS Code `TextDocumentContentChangeEvent`: all columns and offsets in UTF-16 units.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentChange {
    pub start_line: u32,
    pub start_character: u32,
    pub end_line: u32,
    pub end_character: u32,
    pub range_offset: u32,
    pub range_length: u32,
    pub text: String,
}

/// Line start table for one text. Lines split on `\n`, so CRLF keeps its `\r` at the end of the line.
pub struct LineIndex {
    line_byte_starts: Vec<usize>,
    line_utf16_starts: Vec<u32>,
}

impl LineIndex {
    pub fn new(text: &str) -> Self {
        let mut line_byte_starts = vec![0];
        let mut line_utf16_starts = vec![0];
        let mut utf16_total = 0u32;
        for (byte_index, character) in text.char_indices() {
            utf16_total += character.len_utf16() as u32;
            if character == '\n' {
                line_byte_starts.push(byte_index + 1);
                line_utf16_starts.push(utf16_total);
            }
        }
        Self {
            line_byte_starts,
            line_utf16_starts,
        }
    }

    pub fn line_count(&self) -> usize {
        self.line_byte_starts.len()
    }

    /// Updates the index for replacing `old_text[byte_start..byte_end]` with `new_text`.
    /// Call it with the text from before the edit; afterwards the index matches the edited text.
    pub fn apply_edit(&mut self, old_text: &str, byte_start: usize, byte_end: usize, new_text: &str) {
        let start_utf16 = self.utf16_position(old_text, byte_start).2;
        let old_utf16_length = old_text[byte_start..byte_end].encode_utf16().count() as i64;
        let new_utf16_length = new_text.encode_utf16().count() as i64;
        let byte_delta = new_text.len() as i64 - (byte_end - byte_start) as i64;
        let utf16_delta = new_utf16_length - old_utf16_length;

        let first_removed = self.line_byte_starts.partition_point(|&start| start <= byte_start);
        let first_kept = self.line_byte_starts.partition_point(|&start| start <= byte_end);

        let mut inserted_bytes = Vec::new();
        let mut inserted_utf16 = Vec::new();
        let mut utf16_total = start_utf16;
        for (offset, character) in new_text.char_indices() {
            utf16_total += character.len_utf16() as u32;
            if character == '\n' {
                inserted_bytes.push(byte_start + offset + 1);
                inserted_utf16.push(utf16_total);
            }
        }

        for start in &mut self.line_byte_starts[first_kept..] {
            *start = (*start as i64 + byte_delta) as usize;
        }
        for start in &mut self.line_utf16_starts[first_kept..] {
            *start = (*start as i64 + utf16_delta) as u32;
        }
        self.line_byte_starts.splice(first_removed..first_kept, inserted_bytes);
        self.line_utf16_starts.splice(first_removed..first_kept, inserted_utf16);
    }

    /// Updates the index for replacing `old_text[byte_start..byte_end]` with `new_text`, where the
    /// old text is a rope so the edit does not copy the whole document.
    pub fn apply_edit_rope(&mut self, old_text: &Rope, byte_start: usize, byte_end: usize, new_text: &str) {
        let start_utf16 = self.utf16_position_rope(old_text, byte_start).2;
        let old_utf16_length: i64 = old_text.slice(byte_start..byte_end).chars().map(|character| character.len_utf16() as i64).sum();
        let new_utf16_length = new_text.encode_utf16().count() as i64;
        let byte_delta = new_text.len() as i64 - (byte_end - byte_start) as i64;
        let utf16_delta = new_utf16_length - old_utf16_length;

        let first_removed = self.line_byte_starts.partition_point(|&start| start <= byte_start);
        let first_kept = self.line_byte_starts.partition_point(|&start| start <= byte_end);

        let mut inserted_bytes = Vec::new();
        let mut inserted_utf16 = Vec::new();
        let mut utf16_total = start_utf16;
        for (offset, character) in new_text.char_indices() {
            utf16_total += character.len_utf16() as u32;
            if character == '\n' {
                inserted_bytes.push(byte_start + offset + 1);
                inserted_utf16.push(utf16_total);
            }
        }

        for start in &mut self.line_byte_starts[first_kept..] {
            *start = (*start as i64 + byte_delta) as usize;
        }
        for start in &mut self.line_utf16_starts[first_kept..] {
            *start = (*start as i64 + utf16_delta) as u32;
        }
        self.line_byte_starts.splice(first_removed..first_kept, inserted_bytes);
        self.line_utf16_starts.splice(first_removed..first_kept, inserted_utf16);
    }

    /// (line, utf16 column, utf16 offset from document start) for a byte offset in a rope.
    pub fn utf16_position_rope(&self, text: &Rope, byte_offset: usize) -> (u32, u32, u32) {
        let byte_offset = byte_offset.min(text.len());
        let line = self.line_byte_starts.partition_point(|&start| start <= byte_offset) - 1;
        let line_start = self.line_byte_starts[line];
        let column: u32 = text.slice(line_start..byte_offset).chars().map(|character| character.len_utf16() as u32).sum();
        (line as u32, column, self.line_utf16_starts[line] + column)
    }

    /// (line, utf16 column, utf16 offset from document start) for a byte offset.
    pub fn utf16_position(&self, text: &str, byte_offset: usize) -> (u32, u32, u32) {
        let byte_offset = byte_offset.min(text.len());
        let line = self.line_byte_starts.partition_point(|&start| start <= byte_offset) - 1;
        let line_start = self.line_byte_starts[line];
        let column = text[line_start..byte_offset].encode_utf16().count() as u32;
        (line as u32, column, self.line_utf16_starts[line] + column)
    }

    /// Byte offset for a UTF-16 position. Lines and columns past the end clamp to the end.
    pub fn byte_offset(&self, text: &str, line: u32, character: u32) -> usize {
        let Some(&line_start) = self.line_byte_starts.get(line as usize) else {
            return text.len();
        };
        let line_end = match self.line_byte_starts.get(line as usize + 1) {
            Some(&next_start) => next_start,
            None => text.len(),
        };
        let mut remaining = character;
        for (byte_index, current) in text[line_start..line_end].char_indices() {
            let width = current.len_utf16() as u32;
            if remaining < width || current == '\n' {
                return line_start + byte_index;
            }
            remaining -= width;
        }
        line_end
    }
}

/// Content change for replacing a range of a rope with `new_text`.
pub fn content_change_rope(
    old_text: &Rope,
    line_index: &LineIndex,
    byte_start: usize,
    byte_end: usize,
    new_text: &str,
) -> ContentChange {
    let (start_line, start_character, range_offset) = line_index.utf16_position_rope(old_text, byte_start);
    let (end_line, end_character, end_offset) = line_index.utf16_position_rope(old_text, byte_end);
    ContentChange {
        start_line,
        start_character,
        end_line,
        end_character,
        range_offset,
        range_length: end_offset - range_offset,
        text: new_text.to_string(),
    }
}

/// Content change for replacing `old_text[byte_start..byte_end]` with `new_text`.
pub fn content_change(
    old_text: &str,
    line_index: &LineIndex,
    byte_start: usize,
    byte_end: usize,
    new_text: &str,
) -> ContentChange {
    let (start_line, start_character, range_offset) = line_index.utf16_position(old_text, byte_start);
    let (end_line, end_character, end_offset) = line_index.utf16_position(old_text, byte_end);
    ContentChange {
        start_line,
        start_character,
        end_line,
        end_character,
        range_offset,
        range_length: end_offset - range_offset,
        text: new_text.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn change(text: &str, start: usize, end: usize, new_text: &str) -> ContentChange {
        content_change(text, &LineIndex::new(text), start, end, new_text)
    }

    #[test]
    fn insert_after_emoji_counts_two_units() {
        let text = "a😀b";
        let result = change(text, 5, 5, "X");
        assert_eq!((result.start_line, result.start_character), (0, 3));
        assert_eq!((result.range_offset, result.range_length), (3, 0));
    }

    #[test]
    fn replace_emoji_has_length_two() {
        let text = "a😀b";
        let result = change(text, 1, 5, "");
        assert_eq!((result.start_character, result.end_character), (1, 3));
        assert_eq!(result.range_length, 2);
    }

    #[test]
    fn cjk_is_one_unit_each() {
        let text = "漢字テスト";
        let result = change(text, 3, 9, "x");
        assert_eq!((result.start_character, result.end_character), (1, 3));
        assert_eq!((result.range_offset, result.range_length), (1, 2));
    }

    #[test]
    fn crlf_counts_both_characters() {
        let text = "ab\r\ncd\r\nef";
        let result = change(text, 8, 9, "X");
        assert_eq!((result.start_line, result.start_character), (2, 0));
        assert_eq!(result.range_offset, 8 - 0);
        let across = change(text, 1, 4, "");
        assert_eq!((across.start_line, across.end_line, across.end_character), (0, 1, 0));
        assert_eq!(across.range_length, 3);
    }

    #[test]
    fn empty_document() {
        let result = change("", 0, 0, "hi");
        assert_eq!(
            (result.start_line, result.start_character, result.end_line, result.end_character),
            (0, 0, 0, 0)
        );
        assert_eq!(result.range_length, 0);
        assert_eq!(result.text, "hi");
    }

    #[test]
    fn end_of_file_after_trailing_newline() {
        let text = "ab\n";
        let result = change(text, 3, 3, "c");
        assert_eq!((result.start_line, result.start_character, result.range_offset), (1, 0, 3));
    }

    fn assert_incremental(text: &str, start: usize, end: usize, new_text: &str) {
        let mut index = LineIndex::new(text);
        index.apply_edit(text, start, end, new_text);
        let mut edited = text.to_string();
        edited.replace_range(start..end, new_text);
        let fresh = LineIndex::new(&edited);
        assert_eq!(index.line_byte_starts, fresh.line_byte_starts, "{text:?} {start}..{end} {new_text:?}");
        assert_eq!(index.line_utf16_starts, fresh.line_utf16_starts, "{text:?} {start}..{end} {new_text:?}");
    }

    #[test]
    fn incremental_matches_rebuild_for_common_edits() {
        let text = "ab\r\nc😀d\nef\n";
        assert_incremental(text, 1, 1, "\n");
        assert_incremental(text, 1, 1, "x😀\r\ny\nz");
        assert_incremental(text, 1, 9, "");
        assert_incremental(text, 3, 4, "");
        assert_incremental(text, 0, text.len(), "new\nlines\n");
        assert_incremental(text, text.len(), text.len(), "tail");
        assert_incremental("", 0, 0, "a\nb");
    }

    #[test]
    fn incremental_matches_rebuild_for_every_range() {
        let text = "a\r\n😀b\n\nxy";
        let boundaries: Vec<usize> = (0..=text.len()).filter(|&at| text.is_char_boundary(at)).collect();
        for &start in &boundaries {
            for &end in boundaries.iter().filter(|&&end| end >= start) {
                for new_text in ["", "q", "\n", "😀\n\r\n", "a\nb\nc"] {
                    assert_incremental(text, start, end, new_text);
                }
            }
        }
    }

    #[test]
    fn byte_offset_roundtrip_with_emoji() {
        let text = "x\na😀b\n";
        let index = LineIndex::new(text);
        assert_eq!(index.byte_offset(text, 1, 3), 7);
        assert_eq!(index.byte_offset(text, 1, 99), 8);
        assert_eq!(index.byte_offset(text, 9, 0), text.len());
    }
}
