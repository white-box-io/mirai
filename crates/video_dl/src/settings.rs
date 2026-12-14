//! The save folder, kept in `~/.mirai/video_downloader.json`.

use std::path::PathBuf;

fn settings_file() -> PathBuf {
    paths::mirai_dir().join("video_downloader.json")
}

pub fn default_folder() -> PathBuf {
    paths::home_dir().join("Downloads").join("Mirai Videos")
}

pub fn save_folder() -> PathBuf {
    let text = std::fs::read_to_string(settings_file()).ok();
    let saved = text.and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok()).and_then(|json| json.get("folder").and_then(|folder| folder.as_str().map(PathBuf::from)));
    saved.filter(|folder| !folder.as_os_str().is_empty()).unwrap_or_else(default_folder)
}

pub fn set_save_folder(folder: &std::path::Path) {
    let _ = std::fs::create_dir_all(paths::mirai_dir());
    let _ = std::fs::write(settings_file(), serde_json::json!({ "folder": folder.display().to_string() }).to_string());
}
