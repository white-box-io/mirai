//! Rows under the link: running and finished downloads, and the recent list.

use gpui_kit::component::button::Button;
use gpui_kit::component::progress::Progress;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::*;
use std::path::Path;
use video_dl::history::HistoryEntry;

use super::state::{Job, JobState, VideoDownloader};

const RECENT_SHOWN: usize = 8;

fn open_file(path: &Path) {
    let _ = std::process::Command::new("explorer.exe").arg(path).spawn();
}

/// Explorer wants backslashes and the whole `/select,"path"` as one argument.
fn show_in_folder(path: &Path) {
    use std::os::windows::process::CommandExt as _;
    let argument = format!("/select,\"{}\"", path.display().to_string().replace('/', "\\"));
    let _ = std::process::Command::new("explorer.exe").raw_arg(argument).spawn();
}

fn file_buttons(id: SharedString, path: std::path::PathBuf) -> Div {
    let open_path = path.clone();
    h_flex()
        .gap_1()
        .child(Button::new(SharedString::from(format!("{id}-open"))).outline().label("Open").h(px(28.)).on_click(move |_, _, _| open_file(&open_path)))
        .child(Button::new(SharedString::from(format!("{id}-folder"))).outline().label("Show in folder").h(px(28.)).on_click(move |_, _, _| show_in_folder(&path)))
}

pub(super) fn job_row(job: &Job, cx: &mut Context<VideoDownloader>) -> AnyElement {
    let theme = cx.theme();
    let (muted, danger) = (theme.muted_foreground, theme.danger);
    let id = job.id;
    let title = div().text_size(ui::kit::tokens::text_ui(cx)).font_weight(FontWeight::MEDIUM).truncate().child(job.title.clone());
    let body = match &job.state {
        JobState::Running => v_flex()
            .gap_1()
            .child(title)
            .child(Progress::new(SharedString::from(format!("video-dl-job-{id}"))).value(job.percent))
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(div().flex_1().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(muted).child(format!("{:.0}% · {}", job.percent, job.detail)))
                    .child(Button::new(SharedString::from(format!("video-dl-cancel-{id}"))).outline().label("Cancel").h(px(28.)).on_click(cx.listener(move |this, _, _, cx| this.cancel_job(id, cx)))),
            ),
        JobState::Done(path) => v_flex().gap_1().child(title).child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(muted).child("Done")).child(file_buttons(SharedString::from(format!("video-dl-done-{id}")), path.clone())),
        JobState::Failed { message, needs_login } => {
            let hint = if *needs_login { "\nTick \"Use browser cookies\" and try again." } else { "" };
            v_flex().gap_1().child(title).child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(danger).child(format!("{message}{hint}")))
        }
        JobState::Cancelled => v_flex().gap_1().child(title).child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(muted).child("Cancelled")),
    };
    div().w_full().p_2().rounded(ui::kit::tokens::radius_lg()).bg(::theme::palette(cx).recess).child(body).into_any_element()
}

pub(super) fn history_rows(history: &[HistoryEntry], cx: &mut Context<VideoDownloader>) -> Div {
    let muted = cx.theme().muted_foreground;
    let mut column = v_flex().gap_1().child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(muted).child("Recent"));
    for (index, entry) in history.iter().take(RECENT_SHOWN).enumerate() {
        let path = std::path::PathBuf::from(&entry.path);
        column = column.child(
            h_flex()
                .gap_2()
                .items_center()
                .child(v_flex().flex_1().min_w_0().child(div().text_size(ui::kit::tokens::text_ui(cx)).truncate().child(entry.title.clone())).child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(muted).child(entry.when.clone())))
                .child(file_buttons(SharedString::from(format!("video-dl-recent-{index}")), path)),
        );
    }
    column
}
