//! Settings typed as text: font names and the comma-separated exclude lists. A field saves on Enter or when it loses focus,
//! and shows the saved value again whenever it is not being edited (reset, or an edit of settings.json).

use super::*;
use agent::store::Preferences;
use agent::user_settings::schema;
use gpui_kit::component::input::{InputEvent, InputState};
use serde_json::Value;

use super::change::set_setting;

pub(crate) const TEXT_KEYS: [&str; 4] = ["editor.fontFamily", "terminal.fontFamily", "files.exclude", "search.exclude"];

/// The text fields of the settings page, one per text setting.
pub(crate) struct TextFields {
    fields: Vec<(&'static str, Entity<InputState>)>,
}

impl TextFields {
    pub(crate) fn new(window: &mut Window, cx: &mut App) -> Self {
        let preferences = agent::store::load_preferences();
        let fields = TEXT_KEYS
            .iter()
            .map(|&key| {
                let value = text_of_setting(key, &preferences);
                (key, cx.new(|cx| InputState::new(window, cx).placeholder(placeholder(key)).default_value(value)))
            })
            .collect();
        Self { fields }
    }

    pub(crate) fn field(&self, key: &str) -> Option<&Entity<InputState>> {
        self.fields.iter().find(|(field_key, _)| *field_key == key).map(|(_, field)| field)
    }

    /// Saves a field when Enter is pressed in it or it loses focus.
    pub(crate) fn subscribe(&self, window: &mut Window, cx: &mut Context<MiraiWindow>) -> Vec<Subscription> {
        self.fields
            .iter()
            .map(|(key, field)| {
                let key = *key;
                cx.subscribe_in(field, window, move |_, field, event: &InputEvent, _, cx| {
                    if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                        let text = field.read(cx).value().to_string();
                        set_setting(key, value_from_text(key, &text), cx);
                    }
                })
            })
            .collect()
    }

    /// Puts the saved value into every field that is not being edited.
    pub(crate) fn show_saved_values(&self, window: &mut Window, cx: &mut App) {
        super::preferences::with_preferences(|preferences| {
            for (key, field) in &self.fields {
                let saved = text_of_setting(key, preferences);
                let being_edited = field.read(cx).focus_handle(cx).is_focused(window);
                if !being_edited && field.read(cx).value().to_string() != saved {
                    field.update(cx, |input, cx| input.set_value(saved, window, cx));
                }
            }
        });
    }
}

fn placeholder(key: &str) -> &'static str {
    match key {
        "editor.fontFamily" | "terminal.fontFamily" => "JetBrains Mono",
        "files.exclude" => "**/node_modules, *.log",
        _ => "**/dist, *.min.js",
    }
}

/// How a text setting reads in its field.
pub(crate) fn text_of_setting(key: &str, preferences: &Preferences) -> String {
    match schema::find(key).map(|definition| definition.read(preferences)) {
        Some(Value::String(text)) => text,
        Some(Value::Array(items)) => items.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", "),
        _ => String::new(),
    }
}

/// What a typed field saves: text as it is, a list split at commas.
pub(crate) fn value_from_text(key: &str, text: &str) -> Value {
    if matches!(key, "files.exclude" | "search.exclude") {
        let items: Vec<String> = text.split(',').map(str::trim).filter(|item| !item.is_empty()).map(String::from).collect();
        return Value::from(items);
    }
    Value::String(text.trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn a_list_field_splits_at_commas_and_drops_blanks() {
        assert_eq!(value_from_text("files.exclude", " **/node_modules , *.log,, "), serde_json::json!(["**/node_modules", "*.log"]));
        assert_eq!(value_from_text("files.exclude", ""), serde_json::json!([]));
    }

    #[::core::prelude::v1::test]
    fn a_font_field_keeps_its_text_trimmed() {
        assert_eq!(value_from_text("editor.fontFamily", "  Fira Code "), serde_json::json!("Fira Code"));
    }

    #[::core::prelude::v1::test]
    fn saved_lists_read_back_as_comma_text() {
        let preferences = Preferences { files_exclude: vec!["a".into(), "b/**".into()], editor_font_family: "Fira Code".into(), ..Default::default() };
        assert_eq!(text_of_setting("files.exclude", &preferences), "a, b/**");
        assert_eq!(text_of_setting("editor.fontFamily", &preferences), "Fira Code");
        assert_eq!(text_of_setting("search.exclude", &preferences), "");
    }
}
