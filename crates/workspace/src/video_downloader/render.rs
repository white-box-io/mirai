//! The Video downloader window: link row, found video, save folder, downloads, recent list.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::Input;
use gpui_kit::component::progress::Progress;
use gpui_kit::component::{ActiveTheme as _, Selectable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use video_dl::formats::{CONTAINERS, QUALITIES};
use video_dl::probe::VideoInfo;

use super::job_rows::{history_rows, job_row};
use super::state::{EngineState, FetchState, VideoDownloader};

const THUMBNAIL_WIDTH: f32 = 168.;
const THUMBNAIL_HEIGHT: f32 = 94.;

pub(super) fn format_duration(seconds: u64) -> String {
    if seconds >= 3600 { format!("{}:{:02}:{:02}", seconds / 3600, seconds / 60 % 60, seconds % 60) } else { format!("{}:{:02}", seconds / 60, seconds % 60) }
}

impl VideoDownloader {
    fn engine_banner(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let muted = cx.theme().muted_foreground;
        match &self.engine {
            EngineState::Ready => None,
            EngineState::Missing => Some(div().text_size(ui::kit::tokens::text_ui(cx)).text_color(muted).child("The downloader engine is not installed yet.").into_any_element()),
            EngineState::SettingUp { step, percent } => Some(
                v_flex()
                    .gap_1()
                    .child(div().text_size(ui::kit::tokens::text_ui(cx)).child(format!("Setting up video downloader… {percent}%")))
                    .child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(muted).child(*step))
                    .child(Progress::new("video-dl-setup").value(*percent as f32))
                    .into_any_element(),
            ),
            EngineState::Failed(message) => Some(
                v_flex()
                    .gap_1()
                    .child(div().text_size(ui::kit::tokens::text_ui(cx)).text_color(cx.theme().danger).child(format!("Setup failed: {message}")))
                    .child(Button::new("video-dl-retry-setup").outline().label("Try again").h(px(28.)).on_click(cx.listener(|this, _, _, cx| this.setup_engine(false, cx))))
                    .into_any_element(),
            ),
        }
    }

    fn link_row(&self, cx: &mut Context<Self>) -> Div {
        h_flex()
            .gap_2()
            .child(div().flex_1().child(Input::new(&self.url_input).h(px(28.))))
            .child(Button::new("video-dl-paste").outline().label("Paste").h(px(28.)).on_click(cx.listener(|this, _, window, cx| {
                let copied = cx.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default();
                this.url_input.update(cx, |input, cx| input.set_value(copied.trim().to_string(), window, cx));
            })))
            .child(Button::new("video-dl-fetch").primary().label("Fetch").h(px(28.)).on_click(cx.listener(|this, _, _, cx| {
                this.fetch_link(cx);
                cx.notify();
            })))
    }

    fn cookies_row(&self, cx: &mut Context<Self>) -> Checkbox {
        Checkbox::new("video-dl-cookies").label("Use browser cookies (Edge), for private or login-only videos").checked(self.browser_cookies).on_click(cx.listener(|this, _, _, cx| {
            this.browser_cookies = !this.browser_cookies;
            cx.notify();
        }))
    }

    fn fetch_section(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let muted = cx.theme().muted_foreground;
        match &self.fetch {
            FetchState::Idle => None,
            FetchState::Fetching => Some(div().text_size(ui::kit::tokens::text_ui(cx)).text_color(muted).child("Looking up the video…").into_any_element()),
            FetchState::Failed { message, needs_login } => Some(
                v_flex()
                    .gap_1()
                    .child(div().text_size(ui::kit::tokens::text_ui(cx)).text_color(cx.theme().danger).child(message.clone()))
                    .when(*needs_login && !self.browser_cookies, |column| column.child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(muted).child("This one may need a login. Tick \"Use browser cookies\" and press Fetch again.")))
                    .into_any_element(),
            ),
            FetchState::Found { info, thumbnail } => Some(self.found_card(info, thumbnail.clone(), cx).into_any_element()),
        }
    }

    fn choice_buttons(&self, cx: &mut Context<Self>) -> Div {
        let mut qualities = h_flex().gap_1().flex_wrap();
        for quality in QUALITIES {
            qualities = qualities.child(Button::new(SharedString::from(format!("video-dl-quality-{}", quality.label()))).ghost().label(quality.label()).h(px(28.)).selected(self.quality == quality).on_click(cx.listener(move |this, _, _, cx| {
                this.quality = quality;
                cx.notify();
            })));
        }
        let mut containers = h_flex().gap_1();
        for container in CONTAINERS {
            containers = containers.child(Button::new(SharedString::from(format!("video-dl-container-{}", container.label()))).ghost().label(container.label()).h(px(28.)).selected(self.container == container).on_click(cx.listener(move |this, _, _, cx| {
                this.container = container;
                cx.notify();
            })));
        }
        v_flex().gap_1().child(qualities).child(containers)
    }

    fn download_buttons(&self, info: &VideoInfo, cx: &mut Context<Self>) -> Div {
        let url = self.url_input.read(cx).value().to_string();
        let single_video_possible = url.contains("v=") || url.contains("youtu.be/") || info.playlist_count.is_none();
        let mut buttons = h_flex().gap_2().flex_wrap();
        if let Some(count) = info.playlist_count {
            buttons = buttons.child(Button::new("video-dl-playlist").primary().h(px(28.)).label(format!("Download whole playlist ({count} videos)")).on_click(cx.listener(|this, _, _, cx| this.start_download(true, cx))));
        }
        if single_video_possible {
            let label = if info.playlist_count.is_some() { "Just this video" } else { "Download" };
            let button = Button::new("video-dl-download").label(label).h(px(28.)).on_click(cx.listener(|this, _, _, cx| this.start_download(false, cx)));
            buttons = buttons.child(if info.playlist_count.is_some() { button.outline() } else { button.primary() });
        }
        buttons
    }

    fn found_card(&self, info: &VideoInfo, thumbnail: Option<std::path::PathBuf>, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let picture = match thumbnail {
            Some(path) => img(path).w(px(THUMBNAIL_WIDTH)).h(px(THUMBNAIL_HEIGHT)).rounded(ui::kit::tokens::radius_md()).into_any_element(),
            None => div().w(px(THUMBNAIL_WIDTH)).h(px(THUMBNAIL_HEIGHT)).rounded(ui::kit::tokens::radius_md()).bg(theme.muted).into_any_element(),
        };
        let meta = [info.uploader.clone(), info.duration_seconds.map(format_duration), info.max_height.map(|height| format!("up to {height}p"))].into_iter().flatten().collect::<Vec<_>>().join(" · ");
        h_flex()
            .gap_3()
            .items_start()
            .child(div().flex_none().child(picture))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_2()
                    .child(div().text_size(ui::kit::tokens::text_ui(cx)).font_weight(FontWeight::MEDIUM).line_clamp(2).child(info.title.clone()))
                    .child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.muted_foreground).child(meta))
                    .child(self.choice_buttons(cx))
                    .child(self.download_buttons(info, cx)),
            )
    }

    fn folder_row(&self, cx: &mut Context<Self>) -> Div {
        h_flex()
            .gap_2()
            .items_center()
            .child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(cx.theme().muted_foreground).child("Save to"))
            .child(div().flex_1().min_w_0().truncate().text_size(ui::kit::tokens::text_ui(cx)).child(self.folder.display().to_string()))
            .child(Button::new("video-dl-folder").outline().label("Change").h(px(28.)).on_click(cx.listener(|this, _, _, cx| this.pick_folder(cx))))
    }

    fn engine_footer(&self, cx: &mut Context<Self>) -> Div {
        let version = self.engine_version.clone().map(|version| format!("yt-dlp {version}")).unwrap_or_else(|| "yt-dlp not installed".into());
        h_flex()
            .gap_2()
            .items_center()
            .child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(cx.theme().muted_foreground).child(version))
            .child(Button::new("video-dl-update").ghost().label("Update engine").h(px(28.)).on_click(cx.listener(|this, _, _, cx| this.update_engine(cx))))
            .when_some(self.engine_notice.clone(), |row, notice| row.child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(cx.theme().muted_foreground).truncate().child(notice)))
    }
}

impl Render for VideoDownloader {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let border = cx.theme().border;
        let jobs: Vec<AnyElement> = self.jobs.iter().map(|job| job_row(job, cx)).collect();
        v_flex()
            .id("video-downloader")
            .gap_3()
            .max_h(px(620.))
            .overflow_y_scroll()
            .children(self.engine_banner(cx))
            .child(self.link_row(cx))
            .child(self.cookies_row(cx))
            .children(self.fetch_section(cx))
            .child(div().h(px(1.)).bg(border))
            .child(self.folder_row(cx))
            .when(!jobs.is_empty(), |column| column.child(v_flex().gap_2().children(jobs)))
            .when(!self.history.is_empty(), |column| column.child(history_rows(&self.history, cx)))
            .child(self.engine_footer(cx))
    }
}

#[cfg(test)]
mod tests {
    use super::format_duration;

    #[::core::prelude::v1::test]
    fn duration_text() {
        assert_eq!(format_duration(19), "0:19");
        assert_eq!(format_duration(3725), "1:02:05");
    }
}
