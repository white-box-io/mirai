//! Loads Zed-format theme files the user keeps in `~/.mirai/themes/` and `~/.mirai/extensions/<name>/themes/`.

use gpui_kit::component::theme::ThemeRegistry;
use gpui_kit::App;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

/// Every `*.json` theme file under the user's Mirai folder, in a stable order.
pub fn theme_files(home: &Path) -> Vec<PathBuf> {
    let mirai_folder = home.join(".mirai");
    let mut files = json_files_in(&mirai_folder.join("themes"));
    files.extend(extension_theme_files(&mirai_folder.join("extensions")));
    files.sort();
    files
}

/// Loads every user theme file into the registry. Broken files are skipped.
pub fn load_user_themes(cx: &mut App) {
    let Some(home) = home_folder() else { return };
    for path in theme_files(&home) {
        load_theme_file(&path, cx);
    }
}

fn home_folder() -> Option<PathBuf> {
    env::var_os("USERPROFILE").or_else(|| env::var_os("HOME")).map(PathBuf::from)
}

fn load_theme_file(path: &Path, cx: &mut App) {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("mirai: could not read theme {}: {error}", path.display());
            return;
        }
    };
    let text = crate::zed_theme::convert_theme_file(&text);
    if let Err(error) = ThemeRegistry::global_mut(cx).load_themes_from_str(&text) {
        eprintln!("mirai: skipped theme {}: {error:#}", path.display());
    }
}

fn extension_theme_files(extensions_folder: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(extensions_folder) else { return Vec::new() };
    entries
        .filter_map(|entry| entry.ok())
        .flat_map(|entry| json_files_in(&entry.path().join("themes")))
        .collect()
}

fn json_files_in(folder: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(folder) else { return Vec::new() };
    entries
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|path| path.is_file() && path.extension().is_some_and(|extension| extension == "json"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique_test_home() -> PathBuf {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|time| time.as_nanos()).unwrap_or_default();
        env::temp_dir().join(format!("mirai-user-themes-{}-{nanos}", std::process::id()))
    }

    #[::core::prelude::v1::test]
    fn theme_files_lists_json_from_themes_and_extensions() {
        let home = unique_test_home();
        let themes = home.join(".mirai").join("themes");
        let extension_themes = home.join(".mirai").join("extensions").join("sample").join("themes");
        fs::create_dir_all(&themes).expect("create themes folder");
        fs::create_dir_all(&extension_themes).expect("create extension themes folder");
        fs::write(themes.join("b.json"), "{}").expect("write b");
        fs::write(themes.join("a.json"), "{}").expect("write a");
        fs::write(themes.join("notes.txt"), "x").expect("write txt");
        fs::write(extension_themes.join("c.json"), "{}").expect("write c");

        let mut expected = vec![themes.join("a.json"), themes.join("b.json"), extension_themes.join("c.json")];
        expected.sort();
        let found = theme_files(&home);
        fs::remove_dir_all(&home).ok();

        assert_eq!(found, expected);
    }

    #[::core::prelude::v1::test]
    fn theme_files_is_empty_when_folders_are_missing() {
        let home = unique_test_home();
        assert!(theme_files(&home).is_empty());
    }
}
