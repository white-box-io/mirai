//! Reads a VS Code icon theme file (`iconDefinitions`, `fileExtensions`, `folderNames`, ...) into the same
//! `IconTheme` the Zed format produces. Font icons (`fontCharacter`) have no image and are skipped.

use std::collections::HashMap;
use std::path::Path;

use serde_json::Value;

use crate::loader::IconTheme;
use crate::schema::{CollapsedExpandedIcons, IconDefinition, IconThemeEntry};

/// Language id to the file suffixes (without dot) that language opens.
pub type LanguageSuffixes = HashMap<String, Vec<String>>;

const DEFAULT_ICON_KEY: &str = "default";

/// One dark theme, plus a light one when the file has a `light` section. Icon paths in the file are relative
/// to the file itself, so that folder is the theme's root.
pub fn load_vscode_icon_theme(theme_json: &Value, json_path: &Path, name: &str, language_suffixes: &LanguageSuffixes) -> Vec<IconTheme> {
    let Some(root) = json_path.parent() else {
        return Vec::new();
    };
    let definitions = read_definitions(theme_json);
    let mut themes = vec![build_theme(name, true, root, &[theme_json], &definitions, language_suffixes)];
    if let Some(light) = theme_json.get("light").filter(|light| light.is_object()) {
        themes.push(build_theme(name, false, root, &[theme_json, light], &definitions, language_suffixes));
    }
    themes
}

fn build_theme(name: &str, dark: bool, root: &Path, sections: &[&Value], definitions: &HashMap<String, String>, language_suffixes: &LanguageSuffixes) -> IconTheme {
    let mut entry = IconThemeEntry { name: name.to_string(), appearance: if dark { "dark" } else { "light" }.to_string(), ..Default::default() };
    entry.file_icons = definitions.iter().map(|(id, path)| (id.clone(), IconDefinition { path: path.clone() })).collect();
    for section in sections {
        apply_section(&mut entry, section, definitions, language_suffixes);
    }
    IconTheme { name: name.to_string(), dark, root: root.to_path_buf(), definition: entry }
}

fn read_definitions(theme_json: &Value) -> HashMap<String, String> {
    let Some(definitions) = theme_json.get("iconDefinitions").and_then(Value::as_object) else {
        return HashMap::new();
    };
    definitions
        .iter()
        .filter_map(|(id, definition)| Some((id.clone(), definition.get("iconPath")?.as_str()?.to_string())))
        .collect()
}

fn apply_section(entry: &mut IconThemeEntry, section: &Value, definitions: &HashMap<String, String>, language_suffixes: &LanguageSuffixes) {
    if let Some(path) = icon_path(section, "file", definitions) {
        entry.file_icons.insert(DEFAULT_ICON_KEY.to_string(), IconDefinition { path });
    }
    if let Some(path) = icon_path(section, "folder", definitions) {
        entry.directory_icons.collapsed = Some(path);
    }
    if let Some(path) = icon_path(section, "folderExpanded", definitions) {
        entry.directory_icons.expanded = Some(path);
    }
    insert_keys(&mut entry.file_stems, section, "fileNames");
    insert_keys(&mut entry.file_suffixes, section, "fileExtensions");
    apply_folder_names(entry, section, definitions);
    apply_language_ids(entry, section, language_suffixes);
}

fn icon_path(section: &Value, key: &str, definitions: &HashMap<String, String>) -> Option<String> {
    definitions.get(section.get(key)?.as_str()?).cloned()
}

fn insert_keys(target: &mut HashMap<String, String>, section: &Value, key: &str) {
    let Some(map) = section.get(key).and_then(Value::as_object) else {
        return;
    };
    for (pattern, definition_id) in map {
        if let Some(definition_id) = definition_id.as_str() {
            target.insert(pattern.clone(), definition_id.to_string());
        }
    }
}

fn apply_folder_names(entry: &mut IconThemeEntry, section: &Value, definitions: &HashMap<String, String>) {
    for (key, open) in [("folderNames", false), ("folderNamesExpanded", true)] {
        let Some(map) = section.get(key).and_then(Value::as_object) else {
            continue;
        };
        for (folder_name, definition_id) in map {
            let Some(path) = definition_id.as_str().and_then(|id| definitions.get(id)) else {
                continue;
            };
            set_state(entry.named_directory_icons.entry(folder_name.clone()).or_default(), open, path.clone());
        }
    }
}

fn set_state(icons: &mut CollapsedExpandedIcons, open: bool, path: String) {
    if open {
        icons.expanded = Some(path);
    } else {
        icons.collapsed = Some(path);
    }
}

fn apply_language_ids(entry: &mut IconThemeEntry, section: &Value, language_suffixes: &LanguageSuffixes) {
    let Some(map) = section.get("languageIds").and_then(Value::as_object) else {
        return;
    };
    for (language_id, definition_id) in map {
        let (Some(definition_id), Some(suffixes)) = (definition_id.as_str(), language_suffixes.get(language_id)) else {
            continue;
        };
        for suffix in suffixes {
            entry.file_suffixes.entry(suffix.clone()).or_insert_with(|| definition_id.to_string());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const THEME: &str = r#"{
        "iconDefinitions": {
            "_file": {"iconPath": "./icons/file.svg"},
            "_folder": {"iconPath": "./icons/folder.svg"},
            "_folder_open": {"iconPath": "./icons/folder_open.svg"},
            "_src": {"iconPath": "./icons/src.svg"},
            "_rust": {"iconPath": "./icons/rust.svg"},
            "_rust_light": {"iconPath": "./icons/rust_light.svg"},
            "_docker": {"iconPath": "./icons/docker.svg"},
            "_py": {"iconPath": "./icons/py.svg"},
            "_font": {"fontCharacter": "x"}
        },
        "file": "_file",
        "folder": "_folder",
        "folderExpanded": "_folder_open",
        "folderNames": {"src": "_src"},
        "fileExtensions": {"rs": "_rust"},
        "fileNames": {"dockerfile": "_docker"},
        "languageIds": {"python": "_py"},
        "light": {"fileExtensions": {"rs": "_rust_light"}}
    }"#;

    fn themes() -> Vec<IconTheme> {
        let json: Value = serde_json::from_str(THEME).unwrap();
        let languages = LanguageSuffixes::from([("python".to_string(), vec!["py".to_string()])]);
        load_vscode_icon_theme(&json, Path::new("/ext/icons-theme.json"), "Demo", &languages)
    }

    fn disk(parts: &[&str]) -> String {
        let path = parts.iter().fold(Path::new("/ext").to_path_buf(), |path, part| path.join(part));
        format!("disk:{}", path.display())
    }

    #[test]
    fn maps_files_folders_and_languages() {
        let themes = themes();
        let dark = &themes[0];
        assert!(dark.dark);
        assert_eq!(dark.file_icon("main.rs"), Some(disk(&["icons", "rust.svg"])));
        assert_eq!(dark.file_icon("dockerfile"), Some(disk(&["icons", "docker.svg"])));
        assert_eq!(dark.file_icon("tool.py"), Some(disk(&["icons", "py.svg"])));
        assert_eq!(dark.file_icon("notes.xyz"), Some(disk(&["icons", "file.svg"])));
        assert_eq!(dark.folder_icon("src", false), Some(disk(&["icons", "src.svg"])));
        assert_eq!(dark.folder_icon("lib", true), Some(disk(&["icons", "folder_open.svg"])));
    }

    #[test]
    fn light_section_overrides_only_the_light_theme() {
        let themes = themes();
        assert_eq!(themes.len(), 2);
        assert!(!themes[1].dark);
        assert_eq!(themes[1].file_icon("main.rs"), Some(disk(&["icons", "rust_light.svg"])));
        assert_eq!(themes[0].file_icon("main.rs"), Some(disk(&["icons", "rust.svg"])));
    }

    #[test]
    fn font_only_definitions_are_skipped() {
        assert!(!read_definitions(&serde_json::from_str(THEME).unwrap()).contains_key("_font"));
    }
}
