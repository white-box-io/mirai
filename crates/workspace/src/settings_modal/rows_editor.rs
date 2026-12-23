use super::*;
use ui::kit::settings::{settings_card, settings_section};

use super::rows::schema_row;

/// The editor page's sections of settings with keys, in the order they show: title and the keys in it.
const EDITOR_SECTIONS: [(&str, &[&str]); 6] = [
    ("Font", &["editor.fontSize", "editor.fontFamily", "editor.lineHeight", "editor.mouseWheelZoom"]),
    ("Indentation", &["editor.tabSize", "editor.insertSpaces", "editor.detectIndentation", "editor.renderWhitespace"]),
    ("Cursor and guides", &["editor.cursorStyle", "editor.cursorBlinking", "editor.indentGuides", "editor.bracketGuides", "editor.stickyScroll", "editor.errorLens", "editor.rulers"]),
    ("On save", &["files.trimTrailingWhitespace", "files.insertFinalNewline", "editor.formatOnPaste"]),
    ("New files", &["files.eol", "files.encoding"]),
    ("Files and search", &["files.exclude", "search.exclude"]),
];

impl MiraiWindow {
    pub(crate) fn editor_key_sections(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        EDITOR_SECTIONS
            .iter()
            .map(|(title, keys)| {
                let rows = keys.iter().map(|key| schema_row(&self.settings_inputs, *key, cx)).collect();
                settings_section(*title, "", settings_card(rows, cx), cx).into_any_element()
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn every_editor_section_key_is_a_setting_with_text() {
        for (_, keys) in EDITOR_SECTIONS {
            for key in keys {
                assert!(agent::user_settings::schema::find(key).is_some(), "{key} is not a setting");
                assert!(rows::ROW_TEXT.iter().any(|(row_key, _, _)| row_key == key), "{key} has no row text");
            }
        }
    }
}
