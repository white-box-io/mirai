//! Built-in video downloader (yt-dlp + ffmpeg, set up on first use). Opened from the browser Tools menu.
//! The window state lives in a global, so closing the dialog does not stop running downloads.

mod actions;
mod job_rows;
mod page_url;
mod render;
mod state;

use gpui_kit::component::button::Button;
use gpui_kit::component::dialog::{DialogClose, DialogFooter};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::WindowExt as _;
use gpui_kit::*;
use video_dl::engine_setup;
use video_dl::formats::{Container, Quality};

use crate::MiraiWindow;
use page_url::{looks_like_url, video_page_url};
use state::{EngineState, FetchState, VideoDownloader};

const DIALOG_WIDTH: f32 = 720.;

struct VideoDownloaderHandle(Entity<VideoDownloader>);

impl Global for VideoDownloaderHandle {}

impl VideoDownloader {
    fn new(start_url: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let url_input = cx.new(|cx| InputState::new(window, cx).placeholder("Paste a video link (YouTube, Instagram, X, TikTok, Vimeo...)").default_value(start_url));
        cx.subscribe_in(&url_input, window, |this: &mut Self, _, event: &InputEvent, _, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.fetch_link(cx);
                cx.notify();
            }
        })
        .detach();
        let ready = engine_setup::is_ready();
        let mut downloader = Self {
            url_input,
            engine: if ready { EngineState::Ready } else { EngineState::Missing },
            engine_version: if ready { engine_setup::version() } else { None },
            engine_notice: None,
            fetch: FetchState::Idle,
            quality: Quality::Best,
            container: Container::Mp4,
            browser_cookies: false,
            folder: video_dl::settings::save_folder(),
            jobs: Vec::new(),
            history: video_dl::history::load(),
            next_job_id: 1,
        };
        if !ready {
            downloader.setup_engine(false, cx);
        }
        downloader
    }
}

/// The page address when it is a video page, else a link on the clipboard, else nothing.
fn start_url(page_url: Option<&str>, cx: &App) -> String {
    if let Some(url) = page_url.and_then(video_page_url) {
        return url;
    }
    let copied = cx.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default();
    if looks_like_url(&copied) { copied.trim().to_string() } else { String::new() }
}

impl MiraiWindow {
    pub(crate) fn open_video_downloader(&mut self, page_url: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let url = start_url(page_url.as_deref(), cx);
        let downloader = match cx.try_global::<VideoDownloaderHandle>() {
            Some(handle) => {
                let existing = handle.0.clone();
                if !url.is_empty() {
                    existing.update(cx, |this, cx| this.url_input.update(cx, |input, cx| input.set_value(url, window, cx)));
                }
                existing
            }
            None => {
                let created = cx.new(|cx| VideoDownloader::new(url, window, cx));
                cx.set_global(VideoDownloaderHandle(created.clone()));
                created
            }
        };
        agent::sounds::play(agent::sounds::Sound::DialogOpen);
        window.open_dialog(cx, move |dialog, _, _| {
            let footer = DialogFooter::new().child(DialogClose::new().child(Button::new("video-dl-close").label("Close").outline()));
            dialog.title("Video downloader").w(px(DIALOG_WIDTH)).child(downloader.clone()).footer(footer)
        });
    }

    /// Browser Tools menu, EVERYDAY: Video downloader. Starts with the address of the open tab when it is a video page.
    pub(crate) fn browser_tool_video_downloader(&mut self, id: u32, window: &mut Window, cx: &mut Context<Self>) {
        let page_url = self.browsers.get(&id).map(|browser| browser.url.clone());
        self.open_video_downloader(page_url, window, cx);
    }
}
