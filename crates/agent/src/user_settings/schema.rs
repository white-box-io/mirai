//! Every setting that has a dotted key, in the order Settings shows them.

use std::sync::OnceLock;

use super::defs_app::app_defs;
use super::defs_editor::{editor_defs, files_defs, terminal_and_git_defs};
use super::definition::SettingDef;
use crate::store::Preferences;

pub fn all() -> &'static [SettingDef] {
    static DEFS: OnceLock<Vec<SettingDef>> = OnceLock::new();
    DEFS.get_or_init(|| [app_defs(), editor_defs(), files_defs(), terminal_and_git_defs()].concat())
}

pub fn find(key: &str) -> Option<&'static SettingDef> {
    all().iter().find(|definition| definition.key == key)
}

pub fn is_changed(key: &str, preferences: &Preferences) -> bool {
    find(key).is_some_and(|definition| definition.is_changed(preferences))
}

pub fn changed_keys(preferences: &Preferences) -> Vec<&'static str> {
    all().iter().filter(|definition| definition.is_changed(preferences)).map(|definition| definition.key).collect()
}

/// Puts one setting back to its default and saves.
pub fn reset_and_save(key: &str) {
    let Some(definition) = find(key) else { return };
    let mut preferences = crate::store::load_preferences();
    definition.reset(&mut preferences);
    crate::store::save_preferences(&preferences);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_unique() {
        let mut keys: Vec<&str> = all().iter().map(|definition| definition.key).collect();
        keys.sort_unstable();
        let count = keys.len();
        keys.dedup();
        assert_eq!(keys.len(), count);
    }

    #[test]
    fn defaults_are_not_changed_and_every_default_writes_back() {
        let defaults = Preferences::default();
        for definition in all() {
            assert!(!definition.is_changed(&defaults), "{} reads as changed by default", definition.key);
            let mut copy = Preferences::default();
            assert!(definition.write(&mut copy, &definition.default_value()), "{} rejects its own default", definition.key);
            assert!(!definition.is_changed(&copy), "{} changed after writing its default", definition.key);
        }
    }

    #[test]
    fn a_changed_value_is_detected_and_reset_restores_the_default() {
        let mut preferences = Preferences::default();
        let font_size = find("editor.fontSize").unwrap();
        assert!(font_size.write(&mut preferences, &serde_json::json!(18)));
        assert!(is_changed("editor.fontSize", &preferences));
        assert_eq!(changed_keys(&preferences), vec!["editor.fontSize"]);
        font_size.reset(&mut preferences);
        assert!(changed_keys(&preferences).is_empty());
    }

    #[test]
    fn inverted_flags_read_as_the_switch_the_user_sees() {
        let mut preferences = Preferences::default();
        let wrap = find("editor.wordWrap").unwrap();
        assert_eq!(wrap.read(&preferences), serde_json::json!(true));
        wrap.write(&mut preferences, &serde_json::json!(false));
        assert!(preferences.editor_no_wrap);
        assert!(wrap.is_changed(&preferences));
    }

    #[test]
    fn wrong_types_and_out_of_range_values_are_refused() {
        let mut preferences = Preferences::default();
        assert!(!find("editor.fontSize").unwrap().write(&mut preferences, &serde_json::json!(500)));
        assert!(!find("editor.fontSize").unwrap().write(&mut preferences, &serde_json::json!("big")));
        assert!(!find("editor.cursorStyle").unwrap().write(&mut preferences, &serde_json::json!("wavy")));
        assert!(!find("editor.wordWrap").unwrap().write(&mut preferences, &serde_json::json!(1)));
        assert!(changed_keys(&preferences).is_empty());
    }
}
