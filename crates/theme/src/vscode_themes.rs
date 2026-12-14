//! Colour themes from installed VS Code extensions (`~/.mirai/vscode-extensions/`), converted by `vscode_ext`.
//! A VS Code theme whose name is already taken (say a Zed "Monokai") is listed as "Monokai (VS Code)".

use gpui_kit::App;
use gpui_kit::component::theme::ThemeRegistry;
use serde_json::{Value, json};
use vscode_ext::InstalledExtension;

/// Loads the themes of every installed VS Code extension. Broken themes are skipped.
pub(crate) fn load_installed_vscode_themes(cx: &mut App) {
    for extension in vscode_ext::installed() {
        load_vscode_extension_themes(&extension, cx);
    }
}

/// Adds one extension's themes to the picker, for example right after it is installed.
pub fn load_vscode_extension_themes(extension: &InstalledExtension, cx: &mut App) {
    for (label, theme) in converted_themes(extension) {
        let taken = ThemeRegistry::global(cx).themes().contains_key(label.as_str());
        let set = theme_set(extension, theme, taken);
        if let Err(error) = ThemeRegistry::global_mut(cx).load_themes_from_str(&set.to_string()) {
            eprintln!("mirai: skipped VS Code theme {label} from {}: {error:#}", extension.id);
        }
    }
}

fn converted_themes(extension: &InstalledExtension) -> Vec<(String, Value)> {
    extension
        .contributes
        .themes
        .iter()
        .filter_map(|theme| match vscode_ext::convert_theme(&theme.path, &theme.label, &theme.ui_theme) {
            Ok(converted) => Some((theme.label.clone(), converted)),
            Err(error) => {
                eprintln!("mirai: could not read VS Code theme {} from {}: {error:#}", theme.label, extension.id);
                None
            }
        })
        .collect()
}

/// The registry's theme-set JSON for one converted theme, renamed when its name is taken.
fn theme_set(extension: &InstalledExtension, mut theme: Value, name_taken: bool) -> Value {
    if name_taken && let Some(name) = theme.get("name").and_then(Value::as_str).map(str::to_string) {
        theme["name"] = Value::from(format!("{name} (VS Code)"));
    }
    json!({ "name": extension.display_name, "author": extension.id, "themes": [theme] })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn taken_names_get_a_suffix() {
        let extension = InstalledExtension { id: "pub.x".into(), display_name: "X Themes".into(), ..Default::default() };
        let set = theme_set(&extension, json!({"name": "Monokai", "mode": "dark", "colors": {}}), true);
        assert_eq!(set["themes"][0]["name"], "Monokai (VS Code)");
        assert_eq!(set["name"], "X Themes");
        let set = theme_set(&extension, json!({"name": "Fresh", "mode": "dark", "colors": {}}), false);
        assert_eq!(set["themes"][0]["name"], "Fresh");
    }

    #[test]
    fn a_converted_vscode_theme_parses_as_a_registry_theme_set() {
        let folder = std::env::temp_dir().join(format!("mirai-vscode-theme-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("temp folder");
        let file = folder.join("night.json");
        let theme = r##"{
            // VS Code theme files are JSON with comments.
            "name": "Night",
            "colors": { "editor.background": "#101010", "editor.foreground": "#e0e0e0", "focusBorder": "#3794ff", },
            "tokenColors": [
                { "scope": ["keyword", "storage.type"], "settings": { "foreground": "#ff79c6", "fontStyle": "bold" } },
                { "scope": "string", "settings": { "foreground": "#f1fa8c" } },
                { "scope": "comment", "settings": { "foreground": "#6272a4", "fontStyle": "italic" } }
            ]
        }"##;
        std::fs::write(&file, theme).expect("theme file");
        let converted = vscode_ext::convert_theme(&file, "Night", "vs-dark").expect("converts");
        let extension = InstalledExtension { id: "pub.night".into(), display_name: "Night".into(), ..Default::default() };
        let set = theme_set(&extension, converted, false);
        let parsed: gpui_kit::component::theme::ThemeSet = serde_json::from_value(set).expect("registry theme set");
        assert_eq!(parsed.themes.len(), 1);
        let _ = std::fs::remove_dir_all(&folder);
    }
}
