//! Making demos in the Browser pane: phone-size pages, an iPhone frame around shots, and video recording.

pub(crate) mod device;
pub(crate) mod mockup;
mod mockup_3d;
pub(crate) mod recorder;
pub(crate) mod window_recorder;

use std::path::PathBuf;

/// `~/Videos/Mirai` (recordings) — falls back to the temp folder.
pub(crate) fn output_folder() -> PathBuf {
    let folder = std::env::var_os("USERPROFILE").map(|home| PathBuf::from(home).join("Videos").join("Mirai")).unwrap_or_else(|| std::env::temp_dir().join("mirai-recordings"));
    let _ = std::fs::create_dir_all(&folder);
    folder
}

pub(crate) fn stamp() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|elapsed| elapsed.as_millis()).unwrap_or_default()
}
