//! VS Code's occurrence and selection highlights (`editor.occurrencesHighlight`, `editor.selectionHighlight`):
//! a soft fill on every other use of the word under the caret, or of the selected text. Worked out a short
//! moment after the caret stops, by plain text matching (whole words, same case), so it costs no server call.
//! When a VS Code extension highlights symbols for the file (`registerDocumentHighlightProvider`), its uses of the
//! symbol under the caret are shown instead; the text match stays the fallback.

use std::ops::Range;
use std::time::Duration;

use gpui_component::input::{RangeDecoration, RangeDecorationCollection, RangeDecorationStyle};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;

use crate::EditorPane;

const DELAY: Duration = Duration::from_millis(180);
/// More matches than this are left plain: a word used everywhere tells nothing.
const MAX_MATCHES: usize = 2000;
/// Longer selections are not looked for.
const MAX_SELECTION: usize = 200;

#[derive(Default)]
pub(crate) struct Occurrences {
    /// (caret, selection, revision) the shown marks belong to.
    key: Option<(usize, Range<usize>, u64)>,
    task: Option<Task<()>>,
    marks: Option<RangeDecorationCollection>,
}

/// A word character: letters, digits, `_` and `$` (PHP and JS variables).
fn is_word_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'$' || byte >= 0x80
}

/// The word the caret touches, as a byte range.
pub(crate) fn word_at(text: &str, cursor: usize) -> Option<Range<usize>> {
    let bytes = text.as_bytes();
    let cursor = cursor.min(bytes.len());
    let mut start = cursor;
    while start > 0 && is_word_byte(bytes[start - 1]) {
        start -= 1;
    }
    let mut end = cursor;
    while end < bytes.len() && is_word_byte(bytes[end]) {
        end += 1;
    }
    // A leading `$` belongs to the word; anything else must hold a letter or `_`.
    let word = &text[start..end];
    (start < end && word.bytes().any(|byte| byte.is_ascii_alphabetic() || byte == b'_' || byte >= 0x80)).then_some(start..end)
}

/// Every place `needle` stands in `text`; with `whole_word`, only where no word character touches it.
pub(crate) fn find_all(text: &str, needle: &str, whole_word: bool) -> Vec<Range<usize>> {
    let bytes = text.as_bytes();
    let mut found = Vec::new();
    if needle.is_empty() {
        return found;
    }
    let mut from = 0;
    while let Some(at) = text[from..].find(needle) {
        let start = from + at;
        let end = start + needle.len();
        let alone = !whole_word || ((start == 0 || !is_word_byte(bytes[start - 1])) && (end >= bytes.len() || !is_word_byte(bytes[end])));
        if alone {
            found.push(start..end);
            if found.len() > MAX_MATCHES {
                return Vec::new();
            }
        }
        from = end;
    }
    found
}

/// What to mark for this caret and selection: the matches, or nothing when there is just one.
pub(crate) fn occurrences(text: &str, cursor: usize, selection: &Range<usize>) -> Vec<Range<usize>> {
    let matches = if selection.is_empty() {
        let Some(word) = word_at(text, cursor) else { return Vec::new() };
        find_all(text, &text[word], true)
    } else {
        let Some(selected) = text.get(selection.clone()) else { return Vec::new() };
        if selected.len() > MAX_SELECTION || selected.contains('\n') || selected.trim().is_empty() {
            return Vec::new();
        }
        find_all(text, selected, false)
    };
    if matches.len() < 2 { Vec::new() } else { matches }
}

impl EditorPane {
    /// Runs on every editor notify; works out the marks only after the caret rests, and only when it moved.
    pub(crate) fn schedule_occurrences(&mut self, editor_id: EntityId, cx: &mut Context<Self>) {
        let Some(file) = self.files.iter_mut().find(|file| file.editor.entity_id() == editor_id) else { return };
        if file.heavy || file.large_readonly {
            return;
        }
        let state = file.editor.read(cx);
        let range = state.selected_range();
        let key = (state.cursor(), range.start.min(range.end)..range.start.max(range.end), file.revision);
        if file.occurrences.key.as_ref() == Some(&key) {
            return;
        }
        // Only a caret (no selection) asks the extension, as in VS Code.
        let host = (key.1.is_empty() && file.host_doc.is_some() && crate::host_hints::host_serves(&file.path, vscode_exthost::features::registry::ProviderKind::DocumentHighlights))
            .then(|| (file.path.clone(), file.editor.read(cx).text().clone(), key.0));
        file.occurrences.key = Some(key);
        file.occurrences.task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(DELAY).await;
            let from_host = match host {
                Some((path, text, cursor)) => cx.background_executor().spawn(async move { host_occurrences(&path, &text, cursor) }).await,
                None => None,
            };
            this.update(cx, |pane, cx| pane.show_occurrences(editor_id, from_host, cx)).ok();
        }));
    }

    /// `from_host`: the extension's ranges for this caret, used in place of the text match.
    fn show_occurrences(&mut self, editor_id: EntityId, from_host: Option<Vec<Range<usize>>>, cx: &mut Context<Self>) {
        let color = cx.theme().selection.opacity(0.35);
        let Some(file) = self.files.iter_mut().find(|file| file.editor.entity_id() == editor_id) else { return };
        let Some((cursor, selection, _)) = file.occurrences.key.clone() else { return };
        let text = file.editor.read(cx).value();
        let found = from_host.filter(|ranges| ranges.len() > 1).unwrap_or_else(|| occurrences(&text, cursor, &selection));
        let marks: Vec<RangeDecoration> = found
            .into_iter()
            .filter(|range| *range != selection)
            .map(|range| RangeDecoration::new(range).with_style(RangeDecorationStyle::Fill).with_color(color))
            .collect();
        match &file.occurrences.marks {
            Some(collection) => collection.set(marks, cx),
            None => {
                let collection = file.editor.update(cx, |state, cx| state.create_range_decorations_collection(marks, cx));
                file.occurrences.marks = Some(collection);
            }
        }
    }
}

/// The extension's highlights for the symbol at `cursor`, as byte ranges, or None when it gave none.
fn host_occurrences(path: &std::path::Path, text: &gpui_component::input::Rope, cursor: usize) -> Option<Vec<Range<usize>>> {
    use crate::text_edits::{offset_to_position_rope, position_to_offset_rope};
    let ranges = crate::host_hints::host_document_highlights(path, offset_to_position_rope(text, cursor))?;
    let mut found: Vec<Range<usize>> = ranges.into_iter().map(|range| position_to_offset_rope(text, range.start)..position_to_offset_rope(text, range.end)).filter(|range| !range.is_empty()).collect();
    found.sort_by_key(|range| range.start);
    (found.len() <= MAX_MATCHES).then_some(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn words_keep_the_php_dollar() {
        let text = "$user = getUser($user_id); echo $user;";
        let word = word_at(text, 2).unwrap();
        assert_eq!(&text[word.clone()], "$user");
        assert_eq!(find_all(text, "$user", true).len(), 2);
        assert_eq!(occurrences(text, 2, &(2..2)).len(), 2);
        assert!(word_at(text, text.find('=').unwrap() + 1).is_none());
        assert!(word_at("a 123 b", 3).is_none());
    }

    #[::core::prelude::v1::test]
    fn selections_match_anywhere_and_a_lone_match_shows_nothing() {
        let text = "card-body card-body-x .card-body";
        assert_eq!(occurrences(text, 0, &(0..9)).len(), 3);
        assert!(occurrences("only one", 0, &(0..4)).is_empty());
        assert!(occurrences("a\nb a\nb", 0, &(0..3)).is_empty());
    }
}
