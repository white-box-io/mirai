//! Rows with a settings key: they show "changed" and a reset button, and can be found by key or `@modified`.
//! `schema_row` also picks the control from the setting's kind, using the words in `ROW_TEXT`.

use super::*;
use agent::user_settings::definition::Access;
use agent::user_settings::schema;
use ui::kit::settings::{RowMeta, settings_row_with};

use super::change::reset_setting;
use super::controls::{choice_control, stepper_control, switch_control, text_control};
use super::preferences::with_preferences;

/// Title and one-line description of every setting `schema_row` builds.
pub(crate) const ROW_TEXT: &[(&str, &str, &str)] = &[
    ("ui.corners", "Corners", "Sharp, soft or round corners on buttons, cards and panels."),
    ("ui.radius", "Corner radius", "In pixels. Overrides Corners; 0 follows Corners."),
    ("editor.fontSize", "Font size", "Size of the code text, in pixels."),
    ("editor.fontFamily", "Font family", "Name of an installed font. Empty uses JetBrains Mono."),
    ("editor.lineHeight", "Line height", "Times the font size. 0 uses the editor's own."),
    ("editor.errorLens", "Show problems after the line", "Also write a line's error or warning at its end. Off: the text shows when you hover the underline."),
    ("editor.mouseWheelZoom", "Zoom with mouse wheel", "Hold Ctrl and scroll in the editor to change the font size."),
    ("editor.tabSize", "Tab size", "Spaces per indent."),
    ("editor.insertSpaces", "Insert spaces", "The Tab key adds spaces. Off adds a tab character."),
    ("editor.renderWhitespace", "Show whitespace", "Draw marks for spaces and tabs."),
    ("editor.cursorStyle", "Cursor style", "The shape of the text cursor."),
    ("editor.cursorBlinking", "Cursor blinking", "The cursor blinks while you type, and rests after a pause."),
    ("editor.indentGuides", "Indent guides", "Vertical lines at each indent. Files opened after the change use it."),
    ("editor.bracketGuides", "Bracket guides", "A line between the brackets around the cursor."),
    ("editor.stickyScroll", "Sticky scroll", "Keep the current function or class on top while scrolling."),
    ("files.trimTrailingWhitespace", "Trim trailing whitespace", "Remove spaces at the end of lines when saving."),
    ("files.insertFinalNewline", "Insert final newline", "End the file with one empty line when saving."),
    ("editor.formatOnPaste", "Format on paste", "Format code you paste."),
    ("editor.detectIndentation", "Detect indentation", "Use each file's own tabs or spaces and indent size."),
    ("editor.rulers", "Rulers", "Columns for a thin vertical line, like 80, 120."),
    ("files.eol", "Line endings", "For new files. Auto follows the system."),
    ("files.encoding", "Encoding", "For new files."),
    ("files.exclude", "Hide files", "Comma-separated patterns like **/node_modules or *.log. Hidden from the file tree and Ctrl+P."),
    ("search.exclude", "Search exclude", "Comma-separated patterns that project search skips."),
    ("terminal.fontSize", "Terminal font size", "Size of the terminal text, in pixels."),
    ("terminal.fontFamily", "Terminal font", "Name of an installed font. Empty uses JetBrains Mono."),
    ("terminal.shell", "Default shell", "The shell new terminals start. First installed when not chosen."),
    ("git.autofetch", "Auto fetch", "Run git fetch in the background for the open project."),
    ("git.autofetchPeriod", "Fetch interval", "Seconds between automatic fetches."),
    ("workbench.chatOnLeft", "Chat on left", "Show the chat panel left of the editor. Off keeps it on the right, like Cursor."),
    ("workbench.emptyChatBackdrop", "Empty chat backdrop", "A dotted classical scene behind the start-a-thread page, tinted by the theme."),
    ("workbench.threadBackdrop", "Blur backdrop in threads", "Keep the scene behind a running thread, blurred like glass. Off shows no scene."),
    ("workbench.workingAnimation", "Working animation", "The loader shown while a thread runs."),
    ("sounds.enabled", "UI sounds", "Soft sounds when you send, a reply starts or ends, or something fails."),
    ("sounds.volume", "Sound volume", "0 to 100."),
    ("editor.wordWrap", "Word wrap", "Long lines wrap at the edge of the editor."),
    ("editor.formatOnSave", "Format on save", "Runs Prettier on Ctrl+S (project node_modules, else global npm)."),
    ("files.localHistory", "Keep local history", "Keeps a copy on every save for 7 days (50 per file). Editor menu, Local history."),
    ("team.growth", "Team growth", "Ask: the leader asks you before adding a helper. Free: the leader adds helpers itself."),
    ("team.maxSize", "Max team size", "Most members in one team, leader included."),
];

fn text_of(key: &str) -> Option<(&'static str, &'static str)> {
    ROW_TEXT.iter().find(|(row_key, _, _)| *row_key == key).map(|(_, label, description)| (*label, *description))
}

/// A row for a setting that has a key: its label, description and control, with "changed" and reset.
/// `control` is the page's own control; the row only adds the marker and the reset button.
pub(crate) fn keyed_row(key: &'static str, label: &str, description: &str, control: impl IntoElement, cx: &mut Context<MiraiWindow>) -> AnyElement {
    let changed = with_preferences(|preferences| schema::is_changed(key, preferences));
    row_with_changed(key, label, description, control, changed, cx)
}

fn row_with_changed(key: &'static str, label: &str, description: &str, control: impl IntoElement, changed: bool, cx: &mut Context<MiraiWindow>) -> AnyElement {
    let reset = changed.then(|| {
        Button::new(controls::element_id("reset", key))
            .ghost()
            .with_size(px(24.))
            .icon(ui::mirai_icon("undo").text_color(cx.theme().muted_foreground))
            .tooltip("Reset to default")
            .on_click(move |_, _, cx| reset_setting(key, cx))
            .into_any_element()
    });
    settings_row_with(RowMeta { key: key.into(), changed, reset }, label.to_string(), description.to_string(), control, cx).into_any_element()
}

/// A row built from the setting's kind: switch, stepper, tiles or dropdown, or a text field.
pub(crate) fn schema_row(window_inputs: &crate::settings_view::SettingsInputs, key: &'static str, cx: &mut Context<MiraiWindow>) -> AnyElement {
    let (label, description) = text_of(key).unwrap_or((key, ""));
    let Some(definition) = schema::find(key) else { return div().into_any_element() };
    let (value, changed) = with_preferences(|preferences| (definition.read(preferences), schema::is_changed(key, preferences)));
    let control: AnyElement = match definition.access {
        Access::Switch(..) => switch_control(key, value.as_bool().unwrap_or(false)).into_any_element(),
        Access::Number(..) => {
            let range = definition.range.unwrap_or(agent::user_settings::definition::NumberRange { min: 0., max: 100., step: 1. });
            stepper_control(key, value.as_f64().unwrap_or(0.), range, cx).into_any_element()
        }
        Access::Text(..) if !definition.options.is_empty() => choice_control(key, definition.options, value.as_str().unwrap_or(""), cx),
        Access::Text(..) | Access::List(..) => match window_inputs.text_fields.field(key) {
            Some(field) => text_control(field).into_any_element(),
            None => div().into_any_element(),
        },
    };
    row_with_changed(key, label, description, control, changed, cx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn every_row_text_key_is_a_setting() {
        for (key, label, _) in ROW_TEXT {
            assert!(schema::find(key).is_some(), "{key} ({label}) is not in the schema");
        }
    }

    #[::core::prelude::v1::test]
    fn row_text_keys_are_unique() {
        let mut keys: Vec<&str> = ROW_TEXT.iter().map(|(key, _, _)| *key).collect();
        keys.sort_unstable();
        let count = keys.len();
        keys.dedup();
        assert_eq!(keys.len(), count);
    }

    #[::core::prelude::v1::test]
    fn every_setting_has_row_text_or_is_left_to_a_page() {
        let left_to_pages = ["editor.inlineBlame", "editor.minimap", "editor.previewTabs", "files.autoSave", "files.hotExit", "files.uploadOnSave", "files.uploadWithoutAsking", "files.pullOnOpen", "update.mode"];
        for definition in schema::all() {
            let known = ROW_TEXT.iter().any(|(key, _, _)| *key == definition.key) || left_to_pages.contains(&definition.key);
            assert!(known, "{} has no row", definition.key);
        }
    }

    #[::core::prelude::v1::test]
    fn text_settings_have_a_text_field() {
        for key in text_fields::TEXT_KEYS {
            assert!(matches!(schema::find(key).unwrap().access, Access::Text(..) | Access::List(..)));
        }
    }
}
