//! Turns Zed-format theme files (`appearance` + `style`) into the `mode` + `colors` the theme registry reads.
//! Without this, a Zed theme loads with every colour at its default, and the defaults clash
//! (for example a dark primary button with dark text).

use serde_json::{Map, Value};

/// Zed key → registry key. The first Zed key found wins.
const COLOR_MAP: &[(&str, &[&str])] = &[
    ("background", &["background", "editor.background"]),
    ("foreground", &["text", "editor.foreground"]),
    ("border", &["border"]),
    ("input.border", &["border", "border.variant"]),
    ("ring", &["border.focused", "text.accent"]),
    ("muted.background", &["element.background", "surface.background"]),
    ("muted.foreground", &["text.muted"]),
    ("secondary.background", &["element.background"]),
    ("secondary.hover.background", &["element.hover"]),
    ("secondary.active.background", &["element.active", "element.selected"]),
    ("secondary.foreground", &["text"]),
    ("accent.background", &["element.hover", "ghost_element.hover"]),
    ("accent.foreground", &["text"]),
    ("popover.background", &["elevated_surface.background", "surface.background"]),
    ("popover.foreground", &["text"]),
    ("primary.background", &["text.accent"]),
    ("list.hover.background", &["ghost_element.hover", "element.hover"]),
    ("list.active.background", &["ghost_element.selected", "element.selected"]),
    ("list.active.border", &["border.focused"]),
    ("sidebar.background", &["panel.background", "surface.background"]),
    ("sidebar.foreground", &["text"]),
    ("sidebar.border", &["border"]),
    ("sidebar.accent.background", &["ghost_element.hover", "element.hover"]),
    ("sidebar.accent.foreground", &["text"]),
    ("title_bar.background", &["title_bar.background"]),
    ("title_bar.border", &["border"]),
    ("status_bar.background", &["status_bar.background"]),
    ("status_bar.border", &["border"]),
    ("tab_bar.background", &["tab_bar.background"]),
    ("tab.background", &["tab.inactive_background"]),
    ("tab.active.background", &["tab.active_background"]),
    ("tab.foreground", &["text.muted"]),
    ("tab.active.foreground", &["text"]),
    ("scrollbar.thumb.background", &["scrollbar.thumb.background"]),
    ("scrollbar.thumb.hover.background", &["scrollbar.thumb.hover_background"]),
    ("link", &["link_text.hover", "text.accent"]),
    ("link.hover", &["link_text.hover", "text.accent"]),
    ("danger.background", &["error"]),
    ("warning.background", &["warning"]),
    ("success.background", &["success", "created"]),
    ("info.background", &["info"]),
    ("base.red", &["terminal.ansi.red"]),
    ("base.green", &["terminal.ansi.green"]),
    ("base.blue", &["terminal.ansi.blue"]),
    ("base.yellow", &["terminal.ansi.yellow"]),
    ("base.magenta", &["terminal.ansi.magenta"]),
    ("base.cyan", &["terminal.ansi.cyan"]),
];

/// Rewrites every Zed-format theme in the file text; other themes pass through untouched.
pub fn convert_theme_file(text: &str) -> String {
    let Ok(mut file) = serde_json::from_str::<Value>(text) else { return text.to_string() };
    let Some(themes) = file.get_mut("themes").and_then(Value::as_array_mut) else { return text.to_string() };
    for theme in themes.iter_mut().filter_map(Value::as_object_mut) {
        if theme.contains_key("style") && !theme.contains_key("colors") {
            convert_theme(theme);
        }
    }
    file.to_string()
}

fn convert_theme(theme: &mut Map<String, Value>) {
    let style = theme.get("style").and_then(Value::as_object).cloned().unwrap_or_default();
    let dark = theme.get("appearance").and_then(Value::as_str) == Some("dark");
    theme.insert("mode".into(), Value::from(if dark { "dark" } else { "light" }));
    let mut colors = Map::new();
    for (registry_key, zed_keys) in COLOR_MAP {
        if let Some(color) = first_color(&style, zed_keys) {
            colors.insert((*registry_key).into(), Value::from(color));
        }
    }
    if let Some(primary) = colors.get("primary.background").and_then(Value::as_str) {
        colors.insert("primary.foreground".into(), Value::from(readable_text_on(primary)));
    }
    theme.insert("colors".into(), Value::Object(colors));
    theme.insert("highlight".into(), Value::Object(style));
}

fn first_color(style: &Map<String, Value>, zed_keys: &[&str]) -> Option<String> {
    zed_keys.iter().find_map(|key| style.get(*key).and_then(Value::as_str).map(str::to_string))
}

/// Black or white, whichever reads better on the given `#rrggbb[aa]` colour.
fn readable_text_on(hex: &str) -> &'static str {
    let digits = hex.trim_start_matches('#');
    let channel = |start: usize| digits.get(start..start + 2).and_then(|pair| u8::from_str_radix(pair, 16).ok()).unwrap_or(0) as f32 / 255.0;
    let luminance = 0.2126 * channel(0) + 0.7152 * channel(2) + 0.0722 * channel(4);
    if luminance > 0.55 { "#000000" } else { "#ffffff" }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zed_light_theme_gets_mode_colors_and_readable_primary() {
        let text = r##"{"themes":[{"name":"T","appearance":"light","style":{"background":"#ffffff","text":"#000000","text.accent":"#1f6ae2"}}]}"##;
        let converted: Value = serde_json::from_str(&convert_theme_file(text)).unwrap();
        let theme = &converted["themes"][0];
        assert_eq!(theme["mode"], "light");
        assert_eq!(theme["colors"]["primary.background"], "#1f6ae2");
        assert_eq!(theme["colors"]["primary.foreground"], "#ffffff");
        assert_eq!(theme["colors"]["foreground"], "#000000");
    }

    #[test]
    fn registry_format_theme_is_unchanged() {
        let text = r##"{"themes":[{"name":"T","mode":"dark","colors":{"background":"#000000"}}]}"##;
        let converted: Value = serde_json::from_str(&convert_theme_file(text)).unwrap();
        assert!(converted["themes"][0].get("style").is_none());
        assert_eq!(converted["themes"][0]["colors"]["background"], "#000000");
    }
}
