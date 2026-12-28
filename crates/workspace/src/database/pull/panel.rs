use super::format::{bytes_per_second, format_bytes, format_seconds, fraction_done, seconds_left};
use super::jobs::{Job, JobKind, JobStatus};
use crate::database::prelude::*;
use office::db_jobs::JobProgress;
use ui::kit::shell::icon_button::small_icon_button;

fn job_button(id: String, icon: &'static str, tooltip: &'static str, cx: &App) -> Button {
    small_icon_button(SharedString::from(id), icon, cx).tooltip(tooltip)
}

fn progress_bar(fraction: f32, cx: &App) -> Div {
    let palette = ::theme::palette(cx);
    div().h(px(4.)).w_full().rounded_full().bg(palette.field).child(div().h_full().w(relative(fraction)).rounded_full().bg(palette.accent))
}

fn running_numbers(job: &Job, progress: &JobProgress) -> Vec<String> {
    let mut parts = Vec::new();
    if let Some(fraction) = fraction_done(progress) {
        parts.push(format!("{:.0}%", fraction * 100.0));
    }
    match job.kind {
        JobKind::Pull { .. } => {
            parts.push(format!("{}/{} tables", progress.tables_done, progress.tables_total));
            parts.push(format!("{} rows", progress.rows_done));
        }
        JobKind::Import { .. } => parts.push(format!("{} statements", progress.statements_done)),
    }
    parts.push(match progress.bytes_total {
        Some(total) => format!("{} of {}", format_bytes(progress.bytes_done), format_bytes(total)),
        None => format_bytes(progress.bytes_done),
    });
    parts.push(format!("{} elapsed", format_seconds(progress.started.elapsed().as_secs())));
    if let Some(left) = seconds_left(progress) {
        parts.push(format!("{} left", format_seconds(left)));
    }
    let speed = bytes_per_second(progress);
    if speed > 0 {
        parts.push(format!("{}/s", format_bytes(speed)));
    }
    parts
}

fn job_row(title: String, subtitle: String, cx: &App) -> Div {
    let palette = ::theme::palette(cx);
    v_flex()
        .px_3()
        .py_2()
        .gap_1()
        .border_t_1()
        .border_color(palette.line)
        .child(div().text_size(ui::kit::tokens::text_ui(cx)).font_weight(FontWeight::MEDIUM).truncate().child(title))
        .child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text_muted).truncate().child(subtitle))
}

impl MiraiWindow {
    fn render_running_job(&self, job: &Job, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = ::theme::palette(cx);
        let id = job.id;
        let progress = job.latest_progress();
        let numbers = progress.as_ref().map(|progress| running_numbers(job, progress).join(" · ")).unwrap_or_else(|| "Starting…".into());
        let stage = progress.as_ref().map(|progress| if progress.current_table.is_empty() { progress.stage.clone() } else { format!("{}: {}", progress.stage, progress.current_table) }).unwrap_or_default();
        let fraction = progress.as_ref().and_then(fraction_done).unwrap_or(0.0);
        job_row(job.title(), job.subtitle(), cx)
            .child(progress_bar(fraction, cx))
            .child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text).child(numbers))
            .child(h_flex().gap_2().items_center().child(div().flex_1().min_w_0().truncate().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text_muted).child(stage)).child(job_button(format!("db-job-cancel-{id}"), "stop", "Cancel", cx).on_click(cx.listener(move |this, _, _, cx| this.cancel_job(id, cx)))))
    }

    fn render_queued_job(&self, job: &Job, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let id = job.id;
        job_row(job.title(), job.subtitle(), cx).child(h_flex().justify_end().child(job_button(format!("db-job-remove-{id}"), "close", "Remove from queue", cx).on_click(cx.listener(move |this, _, _, cx| this.cancel_job(id, cx)))))
    }

    fn render_finished_job(&self, job: &Job, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = ::theme::palette(cx);
        let id = job.id;
        let (label, tone, detail) = match &job.status {
            JobStatus::Done(note) => ("Done", settings_kit::Tone::Good, note.clone()),
            JobStatus::Cancelled => ("Cancelled", settings_kit::Tone::Warn, String::new()),
            JobStatus::Failed(error) => ("Failed", settings_kit::Tone::Bad, error.clone()),
            _ => ("", settings_kit::Tone::Busy, String::new()),
        };
        let done = matches!(job.status, JobStatus::Done(_));
        job_row(job.title(), job.subtitle(), cx)
            .when(!detail.is_empty(), |row| row.child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).font_family(::theme::CODE_FONT).text_color(palette.text_muted).child(detail)))
            .child(
                h_flex()
                    .gap_1()
                    .items_center()
                    .child(div().flex_1().child(settings_kit::status_badge(label, tone, cx)))
                    .when(done, |row| row.child(Button::new(SharedString::from(format!("db-job-open-{id}"))).ghost().label("Open").on_click(cx.listener(move |this, _, _, cx| this.open_job_database(id, cx)))))
                    .child(Button::new(SharedString::from(format!("db-job-retry-{id}"))).ghost().label("Retry").on_click(cx.listener(move |this, _, _, cx| this.retry_job(id, cx))))
                    .child(job_button(format!("db-job-clear-{id}"), "close", "Remove from list", cx).on_click(cx.listener(move |this, _, _, cx| this.remove_job(id, cx)))),
            )
    }

    fn render_saved_record(&self, record: &office::db_job_history::FinishedRecord, cx: &App) -> AnyElement {
        let palette = ::theme::palette(cx);
        let tone = match record.label.as_str() {
            "Done" => settings_kit::Tone::Good,
            "Failed" => settings_kit::Tone::Bad,
            _ => settings_kit::Tone::Warn,
        };
        job_row(record.title.clone(), record.subtitle.clone(), cx)
            .when(!record.detail.is_empty(), |row| row.child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).font_family(::theme::CODE_FONT).text_color(palette.text_muted).child(record.detail.clone())))
            .child(h_flex().child(settings_kit::status_badge(record.label.clone(), tone, cx)))
            .into_any_element()
    }

    /// Records from earlier sessions: (finished today, older), newest first.
    fn saved_records_by_day(&self, cx: &App) -> (Vec<AnyElement>, Vec<AnyElement>) {
        let today = chrono::Local::now().date_naive();
        let is_today = |record: &&office::db_job_history::FinishedRecord| chrono::DateTime::from_timestamp(record.finished_at, 0).is_some_and(|time| time.with_timezone(&chrono::Local).date_naive() == today);
        let records = self.mysql.tools.earlier.iter().rev();
        let (recent, older): (Vec<_>, Vec<_>) = records.partition(is_today);
        let render = |records: Vec<&office::db_job_history::FinishedRecord>| records.into_iter().map(|record| self.render_saved_record(record, cx)).collect::<Vec<_>>();
        (render(recent), render(older))
    }

    fn jobs_section(&self, title: &'static str, rows: Vec<AnyElement>, cx: &App) -> Div {
        let palette = ::theme::palette(cx);
        v_flex().gap_1().child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).font_weight(FontWeight::MEDIUM).text_color(palette.text_muted).child(format!("{title} ({})", rows.len()))).child(settings_kit::table(cx).children(rows))
    }

    /// Running, queued and finished jobs. Shown in the Pull tab; the drawer can call it too.
    pub(crate) fn render_jobs_panel(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let jobs = &self.mysql.tools.jobs;
        let rows_for = |status: fn(&JobStatus) -> bool| jobs.iter().filter(|job| status(&job.status)).collect::<Vec<_>>();
        let running: Vec<AnyElement> = rows_for(|status| *status == JobStatus::Running).into_iter().map(|job| self.render_running_job(job, cx).into_any_element()).collect();
        let queued: Vec<AnyElement> = rows_for(|status| *status == JobStatus::Queued).into_iter().map(|job| self.render_queued_job(job, cx).into_any_element()).collect();
        let mut finished: Vec<AnyElement> = rows_for(|status| !matches!(status, JobStatus::Running | JobStatus::Queued)).into_iter().rev().map(|job| self.render_finished_job(job, cx).into_any_element()).collect();
        let (finished_earlier_today, older) = self.saved_records_by_day(cx);
        finished.extend(finished_earlier_today);
        let nothing = jobs.is_empty() && self.mysql.tools.earlier.is_empty();
        v_flex()
            .gap_3()
            .when(nothing, |column| column.child(settings_kit::table(cx).child(crate::drawer::state_note("download", "No pulls or imports yet. Start one above.", None, cx))))
            .when(!running.is_empty(), |column| column.child(self.jobs_section("Running", running, cx)))
            .when(!queued.is_empty(), |column| column.child(self.jobs_section("Queued", queued, cx)))
            .when(!finished.is_empty(), |column| column.child(self.jobs_section("Finished today", finished, cx)))
            .when(!older.is_empty(), |column| column.child(self.jobs_section("Earlier", older, cx)))
    }
}
