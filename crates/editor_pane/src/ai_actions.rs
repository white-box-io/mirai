//! Editor features that hand text to the AI composer, multi-cursor next-occurrence, line endings and per-language format on save.

use crate::{EditorPane, status};
use gpui_kit::*;
use std::path::Path;

/// Language group used by the per-language format on save setting.
pub fn format_group(path: &Path) -> &'static str {
    match crate::language::name_for(path) {
        "php" => "php",
        "javascript" | "typescript" | "tsx" => "js/ts",
        "css" => "css",
        "html" => "html",
        "json" => "json",
        "rust" => "rust",
        "python" => "python",
        "markdown" => "md",
        _ => "other",
    }
}

pub const FORMAT_GROUPS: [&str; 8] = ["php", "js/ts", "css", "html", "json", "rust", "python", "md"];

impl EditorPane {
    /// Per-language switches; a language without an entry follows the global switch.
    pub fn set_format_languages(&mut self, languages: std::collections::HashMap<String, bool>) {
        self.format_languages = languages;
    }

    pub(crate) fn should_format_on_save(&self, path: &Path) -> bool {
        self.format_languages.get(format_group(path)).copied().unwrap_or(self.format_on_save)
    }

    pub fn minimap_visible(&self) -> bool {
        self.minimap_on
    }

    pub fn set_minimap_initial(&mut self, on: bool) {
        self.minimap_on = on;
    }

    pub fn set_minimap_visible(&mut self, on: bool, cx: &mut Context<Self>) {
        self.minimap_on = on;
        cx.notify();
    }

    /// The selected text as a fenced block headed by `path:first-last`, plus the selection's byte range.
    pub fn selection_snippet(&self, cx: &App) -> Option<(String, String)> {
        let file = self.files.get(self.active).filter(|file| !file.read_only)?;
        let state = file.editor.read(cx);
        let range = state.selected_range();
        if range.start == range.end {
            return None;
        }
        let text = state.value().to_string();
        let (start, end) = (range.start.min(text.len()), range.end.min(text.len()));
        let first_line = text[..start].matches('\n').count() + 1;
        let last_line = first_line + text[start..end].matches('\n').count();
        let location = format!("{}:{first_line}-{last_line}", file.path.display());
        let language = crate::language::name_for(&file.path);
        let block = format!("{location}\n```{language}\n{}\n```", &text[start..end]);
        Some((location, block))
    }

    /// Path and current buffer text of the shown file (None for read-only tabs).
    pub fn active_text(&self, cx: &App) -> Option<(std::path::PathBuf, String)> {
        let file = self.files.get(self.active).filter(|file| !file.read_only)?;
        Some((file.path.clone(), file.editor.read(cx).value().to_string()))
    }

    /// Replaces the shown file's buffer with `text`; the tab turns unsaved.
    pub fn replace_active_text(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(file) = self.files.get(self.active).filter(|file| !file.read_only) else { return };
        let cursor = file.editor.read(cx).cursor_position();
        file.editor.update(cx, |state, cx| {
            state.set_value(text, window, cx);
            state.set_cursor_position(cursor, window, cx);
        });
        let editor_id = file.editor.entity_id();
        self.color_brackets(editor_id, cx);
        cx.notify();
    }

    /// Ctrl+D: select the word, or add the next match of the selected text as another cursor.
    pub fn add_next_occurrence(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(file) = self.files.get(self.active).filter(|file| !file.read_only) else { return };
        file.editor.update(cx, |state, cx| {
            let text = state.value().to_string();
            let range = state.selected_range();
            if range.start == range.end {
                let (start, end) = word_bounds(&text, range.start);
                if start < end {
                    state.set_selected_range(start..end, cx);
                }
                return;
            }
            let needle = &text[range.clone()];
            let found = text[range.end..].find(needle).map(|at| range.end + at).or_else(|| text.find(needle));
            if let Some(at) = found {
                state.add_selection(at..at + needle.len(), cx);
            }
            let _ = window;
        });
    }

    pub fn active_line_ending(&self) -> Option<&'static str> {
        let file = self.files.get(self.active).filter(|file| !file.read_only)?;
        Some(status::line_ending_of(&file.saved_text))
    }

    /// Converts the whole shown file to CRLF or LF; the tab turns unsaved.
    pub fn toggle_line_ending(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(file) = self.files.get(self.active).filter(|file| !file.read_only) else { return };
        let text = file.editor.read(cx).value().to_string();
        let unix = text.replace("\r\n", "\n");
        let converted = if status::line_ending_of(&text) == "CRLF" { unix } else { unix.replace('\n', "\r\n") };
        let cursor = file.editor.read(cx).cursor_position();
        file.editor.update(cx, |state, cx| {
            state.set_value(converted, window, cx);
            state.set_cursor_position(cursor, window, cx);
        });
        let editor_id = file.editor.entity_id();
        self.color_brackets(editor_id, cx);
        cx.notify();
    }
}

fn word_bounds(text: &str, offset: usize) -> (usize, usize) {
    let is_word = |character: char| character.is_alphanumeric() || character == '_';
    let offset = offset.min(text.len());
    let start = text[..offset].char_indices().rev().take_while(|(_, character)| is_word(*character)).last().map_or(offset, |(index, _)| index);
    let end = text[offset..].char_indices().find(|(_, character)| !is_word(*character)).map_or(text.len(), |(index, _)| offset + index);
    (start, end)
}
