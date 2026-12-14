//! What the Video downloader window remembers while it is open.

use gpui_kit::*;
use std::path::PathBuf;
use video_dl::download::DownloadHandle;
use video_dl::formats::{Container, Quality};
use video_dl::history::HistoryEntry;
use video_dl::probe::VideoInfo;

pub(crate) enum EngineState {
    Ready,
    Missing,
    SettingUp { step: &'static str, percent: u32 },
    Failed(String),
}

pub(crate) enum FetchState {
    Idle,
    Fetching,
    Failed { message: String, needs_login: bool },
    Found { info: VideoInfo, thumbnail: Option<PathBuf> },
}

pub(crate) enum JobState {
    Running,
    Done(PathBuf),
    Failed { message: String, needs_login: bool },
    Cancelled,
}

pub(crate) struct Job {
    pub id: u64,
    pub title: String,
    pub url: String,
    pub percent: f32,
    pub detail: String,
    pub state: JobState,
    pub handle: DownloadHandle,
}

pub(crate) struct VideoDownloader {
    pub url_input: Entity<gpui_kit::component::input::InputState>,
    pub engine: EngineState,
    pub engine_version: Option<String>,
    pub engine_notice: Option<String>,
    pub fetch: FetchState,
    pub quality: Quality,
    pub container: Container,
    pub browser_cookies: bool,
    pub folder: PathBuf,
    pub jobs: Vec<Job>,
    pub history: Vec<HistoryEntry>,
    pub next_job_id: u64,
}
