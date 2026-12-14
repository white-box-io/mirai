//! Video downloader core. yt-dlp does the work, ffmpeg merges video and audio. No UI here.

pub mod download;
pub mod engine_setup;
pub mod formats;
pub mod history;
pub mod probe;
pub mod process;
pub mod progress;
pub mod settings;
