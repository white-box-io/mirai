//! What the buttons do: set up the engine, fetch a link, start and cancel downloads.

use futures::StreamExt as _;
use futures::channel::mpsc::UnboundedSender;
use gpui_kit::*;
use std::path::PathBuf;
use video_dl::download::{DownloadRequest, run_download};
use video_dl::engine_setup::{self, SetupProgress};
use video_dl::probe::{self, VideoInfo, needs_login};
use video_dl::progress::{Progress, format_eta, format_speed};

use super::page_url::looks_like_url;
use super::state::{EngineState, FetchState, Job, JobState, VideoDownloader};

enum SetupEvent {
    Progress(SetupProgress),
    Finished(Result<(), String>),
}

enum JobEvent {
    Progress(Progress),
    Finished(Result<Vec<PathBuf>, String>),
}

impl VideoDownloader {
    /// Runs `work` on a background thread; every value it sends reaches `on_event` on the window thread.
    fn stream_from_background<T: Send + 'static>(
        cx: &mut Context<Self>,
        work: impl FnOnce(UnboundedSender<T>) + Send + 'static,
        on_event: impl Fn(&mut Self, T, &mut Context<Self>) + 'static,
    ) {
        let (sender, mut receiver) = futures::channel::mpsc::unbounded();
        cx.background_executor().spawn(async move { work(sender) }).detach();
        cx.spawn(async move |this, cx| {
            while let Some(event) = receiver.next().await {
                let alive = this.update(cx, |this, cx| {
                    on_event(this, event, cx);
                    cx.notify();
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    pub(crate) fn setup_engine(&mut self, then_fetch: bool, cx: &mut Context<Self>) {
        self.engine = EngineState::SettingUp { step: "Setting up video downloader", percent: 0 };
        let work = |sender: UnboundedSender<SetupEvent>| {
            let progress_sender = sender.clone();
            let outcome = engine_setup::setup(move |progress| {
                let _ = progress_sender.unbounded_send(SetupEvent::Progress(progress));
            });
            let _ = sender.unbounded_send(SetupEvent::Finished(outcome.map_err(|error| format!("{error:#}"))));
        };
        Self::stream_from_background(cx, work, move |this, event, cx| match event {
            SetupEvent::Progress(progress) => this.engine = EngineState::SettingUp { step: progress.step, percent: progress.percent },
            SetupEvent::Finished(Ok(())) => {
                this.engine = EngineState::Ready;
                this.engine_version = engine_setup::version();
                if then_fetch {
                    this.fetch_link(cx);
                }
            }
            SetupEvent::Finished(Err(message)) => this.engine = EngineState::Failed(message),
        });
    }

    pub(crate) fn update_engine(&mut self, cx: &mut Context<Self>) {
        self.engine_notice = Some("Updating the engine...".into());
        let work = cx.background_executor().spawn(async move { engine_setup::update_engine().map_err(|error| format!("{error:#}")) });
        cx.spawn(async move |this, cx| {
            let outcome = work.await;
            let _ = this.update(cx, |this, cx| {
                this.engine_version = engine_setup::version();
                this.engine_notice = Some(outcome.unwrap_or_else(|message| format!("Update failed: {message}")));
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn fetch_link(&mut self, cx: &mut Context<Self>) {
        let url = self.url_input.read(cx).value().trim().to_string();
        if !looks_like_url(&url) {
            self.fetch = FetchState::Failed { message: "Paste a full link that starts with https://".into(), needs_login: false };
            return;
        }
        if !matches!(self.engine, EngineState::Ready) {
            if !matches!(self.engine, EngineState::SettingUp { .. }) {
                self.setup_engine(true, cx);
            }
            return;
        }
        self.fetch = FetchState::Fetching;
        let browser_cookies = self.browser_cookies;
        let work = cx.background_executor().spawn(async move {
            let info = probe::probe(&engine_setup::yt_dlp_path(), &url, browser_cookies).map_err(|error| format!("{error:#}"))?;
            let thumbnail = info.thumbnail_url.as_deref().and_then(|link| probe::fetch_thumbnail(link).ok());
            Ok::<(VideoInfo, Option<PathBuf>), String>((info, thumbnail))
        });
        cx.spawn(async move |this, cx| {
            let outcome = work.await;
            let _ = this.update(cx, |this, cx| {
                this.fetch = match outcome {
                    Ok((info, thumbnail)) => FetchState::Found { info, thumbnail },
                    Err(message) => FetchState::Failed { needs_login: needs_login(&message), message },
                };
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn start_download(&mut self, whole_playlist: bool, cx: &mut Context<Self>) {
        let FetchState::Found { info, .. } = &self.fetch else { return };
        let title = info.title.clone();
        let url = self.url_input.read(cx).value().trim().to_string();
        let request = DownloadRequest { url: url.clone(), folder: self.folder.clone(), quality: self.quality, container: self.container, whole_playlist, browser_cookies: self.browser_cookies };
        let (id, handle) = (self.next_job_id, video_dl::download::DownloadHandle::default());
        self.next_job_id += 1;
        let title = if whole_playlist { format!("{title} (playlist)") } else { title };
        self.jobs.insert(0, Job { id, title: title.clone(), url: url.clone(), percent: 0.0, detail: "Starting...".into(), state: JobState::Running, handle: handle.clone() });
        let work = move |sender: UnboundedSender<JobEvent>| {
            let progress_sender = sender.clone();
            let outcome = run_download(&engine_setup::yt_dlp_path(), &engine_setup::ffmpeg_path(), &request, &handle, move |progress| {
                let _ = progress_sender.unbounded_send(JobEvent::Progress(progress));
            });
            let _ = sender.unbounded_send(JobEvent::Finished(outcome.map_err(|error| format!("{error:#}"))));
        };
        Self::stream_from_background(cx, work, move |this, event, cx| this.on_job_event(id, event, cx));
        cx.notify();
    }

    fn on_job_event(&mut self, id: u64, event: JobEvent, _cx: &mut Context<Self>) {
        let Some(job) = self.jobs.iter_mut().find(|job| job.id == id) else { return };
        match event {
            JobEvent::Progress(progress) => {
                job.percent = progress.percent;
                job.detail = progress_text(&progress);
            }
            JobEvent::Finished(Ok(files)) => {
                let saved = files.into_iter().next().unwrap_or_default();
                job.percent = 100.0;
                job.state = JobState::Done(saved.clone());
                let entry = video_dl::history::HistoryEntry { title: job.title.clone(), url: job.url.clone(), path: saved.display().to_string(), when: chrono::Local::now().format("%Y-%m-%d %H:%M").to_string() };
                self.history = video_dl::history::add(entry);
            }
            JobEvent::Finished(Err(message)) if message == "Cancelled" => job.state = JobState::Cancelled,
            JobEvent::Finished(Err(message)) => job.state = JobState::Failed { needs_login: needs_login(&message), message },
        }
    }

    pub(crate) fn cancel_job(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(job) = self.jobs.iter_mut().find(|job| job.id == id) else { return };
        let handle = job.handle.clone();
        job.state = JobState::Cancelled;
        cx.background_executor().spawn(async move { handle.cancel() }).detach();
        cx.notify();
    }

    pub(crate) fn pick_folder(&mut self, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions { files: false, directories: true, multiple: false, prompt: Some("Save videos here".into()) });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(folders))) = picked.await else { return };
            let Some(folder) = folders.into_iter().next() else { return };
            let _ = this.update(cx, |this, cx| {
                video_dl::settings::set_save_folder(&folder);
                this.folder = folder;
                cx.notify();
            });
        })
        .detach();
    }
}

fn progress_text(progress: &Progress) -> String {
    let mut parts = Vec::new();
    if let Some(index) = progress.playlist_index {
        parts.push(format!("Video {index}"));
    }
    parts.extend(progress.speed_bytes.map(format_speed));
    parts.extend(progress.eta_seconds.map(|seconds| format!("{} left", format_eta(seconds))));
    if parts.is_empty() { "Downloading...".into() } else { parts.join(" · ") }
}
