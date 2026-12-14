//! The one startup that gives every Mirai window its look: gpui-kit init plus Mirai's themes,
//! fonts and sizes. Mirai and the gallery both call `init_look`, so they render identically.

use gpui_kit::App;

/// Loads the active themes and fonts. Call once after `gpui_kit::application()`, before any window.
pub fn init_look(dark: bool, cx: &mut App) {
    gpui_kit::init(cx);
    let preferences = agent::store::load_preferences();
    theme::init(dark, &preferences.dark_theme_name, &preferences.light_theme_name, cx);
}
