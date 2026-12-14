use super::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineContext {
    pub leading_line_content: String,
    pub character_count_delta: i64,
}

impl LineContext {
    pub fn new(leading_line_content: &str, character_count_delta: i64) -> Self {
        Self { leading_line_content: leading_line_content.to_string(), character_count_delta }
    }
}

/// A completion item described only by the fields the model reads.
#[derive(Clone, Debug)]
pub struct SuggestItem {
    pub label: String,
    pub filter_text: Option<String>,
    pub sort_text: Option<String>,
    pub kind: i64,
    pub insert_text: String,
    pub position: Position,
    pub range_start_column: i64,
    pub range_length: usize,
    pub provider_rank: usize,
    pub incomplete: bool,
}

impl SuggestItem {
    pub fn new(label: &str, overwrite_before: usize) -> Self {
        Self {
            label: label.to_string(),
            filter_text: None,
            sort_text: None,
            kind: 0,
            insert_text: label.to_string(),
            position: Position::new(1, 1),
            // Mirrors the test helper's range: startColumn = position.column - overwriteBefore.
            range_start_column: 1 - overwrite_before as i64,
            range_length: overwrite_before,
            provider_rank: 0,
            incomplete: false,
        }
    }

    pub fn at(mut self, line: usize, column: usize) -> Self {
        self.range_start_column = column as i64 - self.range_length as i64;
        self.position = Position::new(line, column);
        self
    }

    pub fn with_kind(mut self, kind: i64) -> Self {
        self.kind = kind;
        self
    }

    pub fn with_incomplete(mut self, incomplete: bool) -> Self {
        self.incomplete = incomplete;
        self
    }

    pub fn with_sort_text(mut self, sort_text: &str) -> Self {
        self.sort_text = Some(sort_text.to_string());
        self
    }

    pub fn with_filter_text(mut self, filter_text: &str) -> Self {
        self.filter_text = Some(filter_text.to_string());
        self
    }

    pub(super) fn is_invalid(&self) -> bool {
        self.label.is_empty()
    }
}
