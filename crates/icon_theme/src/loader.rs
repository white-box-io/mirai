use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use crate::schema::{IconThemeEntry, IconThemeFamily};

pub struct IconTheme {
    pub name: String,
    pub dark: bool,
    pub(crate) root: PathBuf,
    pub(crate) definition: IconThemeEntry,
}

pub fn load_icon_themes(extensions_root: &Path) -> Vec<IconTheme> {
    let Ok(extension_entries) = fs::read_dir(extensions_root) else {
        return Vec::new();
    };
    extension_entries
        .flatten()
        .flat_map(|entry| load_extension_icon_themes(&entry.path()))
        .collect()
}

fn load_extension_icon_themes(extension_dir: &Path) -> Vec<IconTheme> {
    let Ok(icon_theme_files) = fs::read_dir(extension_dir.join("icon_themes")) else {
        return Vec::new();
    };
    icon_theme_files
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .flat_map(|json_path| load_family_file(&json_path, extension_dir))
        .collect()
}

fn load_family_file(json_path: &Path, extension_dir: &Path) -> Vec<IconTheme> {
    match read_family(json_path) {
        Ok(family) => family
            .themes
            .into_iter()
            .map(|entry| build_icon_theme(entry, extension_dir))
            .collect(),
        Err(error) => {
            eprintln!("icon_theme: skipped {}: {error}", json_path.display());
            Vec::new()
        }
    }
}

fn read_family(json_path: &Path) -> Result<IconThemeFamily, Box<dyn Error>> {
    let text = fs::read_to_string(json_path)?;
    Ok(serde_json::from_str(&text)?)
}

fn build_icon_theme(entry: IconThemeEntry, extension_dir: &Path) -> IconTheme {
    IconTheme {
        name: entry.name.clone(),
        dark: entry.appearance == "dark",
        root: extension_dir.to_path_buf(),
        definition: entry,
    }
}
