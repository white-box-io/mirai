//! Changing one setting by its key. The window applies the new value to the running app on its next frame.

use agent::user_settings::schema;
use gpui_kit::App;
use serde_json::Value;

/// Writes `value` into the setting `key`, saves, and repaints. A value of the wrong type or out of range is ignored.
pub(crate) fn set_setting(key: &str, value: Value, cx: &mut App) {
    let Some(definition) = schema::find(key) else { return };
    let mut preferences = agent::store::load_preferences();
    if definition.write(&mut preferences, &value) {
        agent::store::save_preferences(&preferences);
        if key == "update.mode" {
            crate::update_status::apply_saved_mode(cx);
        }
    }
    cx.refresh_windows();
}

/// Puts the setting `key` back to its default.
pub(crate) fn reset_setting(key: &str, cx: &mut App) {
    schema::reset_and_save(key);
    cx.refresh_windows();
}
