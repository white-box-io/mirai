//! Filters and sorts the language server's completions the way VS Code does (the `suggest` crate is
//! VS Code's own code, ported), and falls back to words from the file when the server has none.

use lsp_types::{CompletionItem, CompletionItemKind};
use std::ops::Range;
use suggest::completion_model::{CompletionModel, LineContext, SnippetSortOrder, SuggestItem, vscode_kind};
use suggest::filters;
use suggest::word_distance;
use suggest::word_suggest;

/// VS Code's cap on words offered from the document.
const MAX_WORD_SUGGESTIONS: usize = 10_000;

/// The text of the cursor's line up to the cursor, and the cursor's 0-based line.
fn leading_line(text: &str, offset: usize) -> (&str, usize) {
    let before = &text[..text.floor_char_boundary(offset)];
    let line_start = before.rfind('\n').map_or(0, |newline| newline + 1);
    (&before[line_start..], before.matches('\n').count())
}

fn is_word_char(character: char) -> bool {
    character.is_alphanumeric() || character == '_' || character == '$'
}

/// The word being typed: the word characters right before the cursor.
fn typed_word(leading: &str) -> &str {
    let start = leading.char_indices().rev().take_while(|(_, character)| is_word_char(*character)).last().map_or(leading.len(), |(index, _)| index);
    &leading[start..]
}

fn suggest_item(item: &CompletionItem, line: usize, column: usize, overwrite_before: usize) -> SuggestItem {
    let mut suggest_item = SuggestItem::new(&item.label, overwrite_before).at(line + 1, column);
    suggest_item.kind = item.kind.map_or(vscode_kind(0), |kind| vscode_kind(lsp_kind_number(kind)));
    suggest_item.filter_text = item.filter_text.clone();
    suggest_item.sort_text = item.sort_text.clone();
    suggest_item.insert_text = item.insert_text.clone().unwrap_or_else(|| item.label.clone());
    suggest_item
}

fn lsp_kind_number(kind: CompletionItemKind) -> u32 {
    serde_json::to_value(kind).ok().and_then(|value| value.as_u64()).unwrap_or(0) as u32
}

/// The server's items, filtered by the typed word and in VS Code's order.
pub fn rank(items: Vec<CompletionItem>, text: &str, offset: usize) -> Vec<CompletionItem> {
    let (leading, line) = leading_line(text, offset);
    let column = leading.chars().count() + 1;
    let overwrite_before = typed_word(leading).chars().count();
    let suggest_items = items.iter().map(|item| suggest_item(item, line, column, overwrite_before)).collect();
    let mut model = CompletionModel::new(
        suggest_items,
        column,
        LineContext::new(leading, 0),
        &word_distance::NONE,
        true,
        SnippetSortOrder::Inline,
        None,
    );
    let order: Vec<usize> = model.items().iter().map(|scored| scored.idx).collect();
    let mut slots: Vec<Option<CompletionItem>> = items.into_iter().map(Some).collect();
    order.into_iter().filter_map(|index| slots.get_mut(index).and_then(Option::take)).collect()
}

/// VS Code's Emmet entry: in markup files, the abbreviation before the cursor as the first item, inserted as a
/// snippet (cursor lands where Emmet's `$0` is).
pub fn emmet_item(path: &std::path::Path, text: &str, offset: usize) -> Option<CompletionItem> {
    if !crate::emmet::is_markup_file(path) {
        return None;
    }
    let (leading, line) = leading_line(text, offset);
    let indent: String = leading.chars().take_while(|character| *character == ' ' || *character == '\t').collect();
    let (replace_length, expansion) = crate::emmet::expand(leading, &indent)?;
    let abbreviation = &leading[leading.len() - replace_length..];
    let column_end = leading.encode_utf16().count() as u32;
    let column_start = leading[..leading.len() - replace_length].encode_utf16().count() as u32;
    let range = lsp_types::Range::new(lsp_types::Position::new(line as u32, column_start), lsp_types::Position::new(line as u32, column_end));
    Some(CompletionItem {
        label: abbreviation.to_string(),
        kind: Some(CompletionItemKind::SNIPPET),
        detail: Some("Emmet Abbreviation".to_string()),
        filter_text: Some(abbreviation.to_string()),
        insert_text_format: Some(lsp_types::InsertTextFormat::SNIPPET),
        text_edit: Some(lsp_types::CompletionTextEdit::Edit(lsp_types::TextEdit::new(range, expansion))),
        ..Default::default()
    })
}

/// VS Code's word-based suggestions: every other word in the file, shown when the server gave nothing.
pub fn words_from_file(text: &str, offset: usize) -> Vec<CompletionItem> {
    let (leading, _) = leading_line(text, offset);
    let current_word = typed_word(leading);
    let current_word = (!current_word.is_empty()).then_some(current_word);
    word_suggest::words_in_text(text, current_word, MAX_WORD_SUGGESTIONS)
        .into_iter()
        .map(|word| CompletionItem { label: word, kind: Some(CompletionItemKind::TEXT), ..Default::default() })
        .collect()
}

/// Byte ranges of the label that the typed word matched, as VS Code paints them.
pub fn highlight(query: &str, item: &CompletionItem) -> Vec<Range<usize>> {
    let pattern: Vec<char> = query.chars().collect();
    if pattern.is_empty() {
        return Vec::new();
    }
    let word: Vec<char> = item.label.chars().collect();
    let lower = |chars: &[char]| chars.iter().flat_map(|character| character.to_lowercase()).collect::<Vec<char>>();
    let score = filters::fuzzy_score_graceful_aggressive(&pattern, &lower(&pattern), 0, &word, &lower(&word), 0);
    let byte_offsets: Vec<usize> = item.label.char_indices().map(|(index, _)| index).chain([item.label.len()]).collect();
    filters::create_matches(score.as_ref())
        .into_iter()
        .filter_map(|matched| Some(*byte_offsets.get(matched.start)?..*byte_offsets.get(matched.end)?))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(label: &str) -> CompletionItem {
        CompletionItem { label: label.into(), kind: Some(CompletionItemKind::FUNCTION), ..Default::default() }
    }

    #[test]
    fn typed_word_drops_non_matches_and_keeps_fuzzy_ones() {
        let text = "<?php\n$x = gmdi";
        let ranked = rank(vec![item("DivisionByZeroError"), item("gmp_div"), item("strlen")], text, text.len());
        let labels: Vec<&str> = ranked.iter().map(|item| item.label.as_str()).collect();
        assert_eq!(labels, ["gmp_div"]);
    }

    #[test]
    fn empty_word_keeps_everything() {
        let text = "$x = ";
        assert_eq!(rank(vec![item("b"), item("a")], text, text.len()).len(), 2);
    }

    #[test]
    fn file_words_skip_the_word_being_typed() {
        let text = "alpha beta alp";
        let labels: Vec<String> = words_from_file(text, text.len()).into_iter().map(|item| item.label).collect();
        assert!(labels.contains(&"alpha".to_string()));
        assert!(!labels.contains(&"alp".to_string()));
    }

    #[::core::prelude::v1::test]
    fn ranked_items_keep_detail_and_documentation() {
        let text = "<?php\n$x = gmp";
        let documented = CompletionItem {
            label: "gmp_div".into(),
            kind: Some(CompletionItemKind::FUNCTION),
            detail: Some("gmp_div(GMP $a, GMP $b): GMP".into()),
            documentation: Some(lsp_types::Documentation::String("Divides two numbers.".into())),
            ..Default::default()
        };
        let ranked = rank(vec![documented], text, text.len());
        assert_eq!(ranked[0].detail.as_deref(), Some("gmp_div(GMP $a, GMP $b): GMP"));
        assert!(matches!(&ranked[0].documentation, Some(lsp_types::Documentation::String(text)) if text == "Divides two numbers."));
    }

    #[test]
    fn highlight_marks_matched_letters() {
        assert_eq!(highlight("gd", &item("gmp_div")), vec![0..1, 4..5]);
    }
}
