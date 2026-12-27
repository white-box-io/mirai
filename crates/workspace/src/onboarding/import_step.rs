//! Step 3: bring an earlier setup (T3, PointX4) into Mirai and list the projects Mirai already knows.
//! Shown only when there is something to bring in or show.

use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::*;

use super::logic::{capitalize, number_word};
use super::screen::{ButtonSpec, Screen};
use super::tokens::stage_card;
use super::Action;
use crate::MiraiWindow;

const PREVIEW_LIMIT: usize = 4;
const STAGE_MAX_WIDTH: f32 = 880.;

pub(super) enum ImportProgress {
    Idle,
    Running,
    Done(String),
    Failed(String),
}

struct KnownProject {
    title: String,
    folder: String,
}

impl MiraiWindow {
    fn known_projects(&self) -> Vec<KnownProject> {
        self.hub.read().projects.iter().map(|project| KnownProject { title: project.title.clone(), folder: project.folder.clone() }).collect()
    }

    /// True when the step has anything to offer: an importable setup or projects to list.
    pub(super) fn import_offered(&self) -> bool {
        self.onboarding.import_available || !self.hub.read().projects.is_empty()
    }

    pub(super) fn import_screen(&self, number: String, cx: &App) -> Screen {
        let projects = self.known_projects();
        let running = matches!(self.onboarding.import, ImportProgress::Running);
        let statement = match projects.len() {
            0 => "Your earlier setup can come along".to_string(),
            1 => "One project is already on this computer.".to_string(),
            count => format!("{} projects are already on this computer.", capitalize(&number_word(count))),
        };
        let mut screen = Screen::new("Bring your work.", statement, "Mirai found them in your earlier setup. Folders stay where they are, and nothing is deleted or changed in the old setup.");
        screen.number = Some(number);
        screen.secondary = Some(ButtonSpec::outline("Back", Action::Back).disabled(running));
        if self.onboarding.import_available {
            let label = if running { "Importing\u{2026}" } else { "Import setup" };
            screen.primary = Some(ButtonSpec::primary(label, Action::ImportSetup).disabled(running));
            screen.extras = vec![ButtonSpec::outline("Not now", Action::Next).disabled(running)];
        } else {
            screen.primary = Some(ButtonSpec::primary("Continue", Action::Next));
        }
        screen.stage_background = Some(::theme::palette(cx).panel.opacity(0.85));
        screen.stage = Some(self.import_stage(&projects, cx));
        screen
    }

    fn import_stage(&self, projects: &[KnownProject], cx: &App) -> AnyElement {
        let palette = ::theme::palette(cx);
        let mut column = v_flex().w_full().max_w(px(STAGE_MAX_WIDTH)).mx_auto().gap(px(16.)).px(px(32.)).pt(px(40.)).pb(px(40.));
        if !projects.is_empty() {
            column = column.child(self.project_preview(projects, cx));
        }
        match &self.onboarding.import {
            ImportProgress::Done(message) => column = column.child(div().text_size(ui::synara::ui_size(cx)).text_color(palette.text_muted).child(message.clone())),
            ImportProgress::Failed(message) => column = column.child(div().text_size(ui::synara::ui_size(cx)).text_color(palette.red).child(message.clone())),
            ImportProgress::Idle | ImportProgress::Running => {}
        }
        column.into_any_element()
    }

    fn project_preview(&self, projects: &[KnownProject], cx: &App) -> AnyElement {
        let theme = cx.theme();
        let palette = ::theme::palette(cx);
        let rows = projects.iter().take(PREVIEW_LIMIT).map(|project| {
            h_flex()
                .items_center()
                .gap(px(12.))
                .px(px(12.))
                .py(px(10.))
                .child(
                    div()
                        .size(px(16.))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(ui::kit::scale::radius_none())
                        .bg(theme.primary)
                        .child(ui::mirai_icon("check").size(px(12.)).text_color(theme.primary_foreground)),
                )
                .child(div().w(px(176.)).flex_none().truncate().text_size(ui::synara::ui_size(cx)).font_weight(FontWeight::MEDIUM).text_color(palette.text).child(project.title.clone()))
                .child(div().flex_1().min_w_0().truncate().text_size(ui::synara::ui_sm_size(cx)).text_color(palette.text_muted).child(project.folder.clone()))
        });
        let remaining = projects.len().saturating_sub(PREVIEW_LIMIT);
        let note = (remaining > 0).then(|| div().pl(px(40.)).pr(px(12.)).pt(px(4.)).pb(px(8.)).text_size(ui::synara::ui_sm_size(cx)).text_color(palette.text_muted).child(format!("{remaining} more")));
        stage_card(cx).p(px(8.)).children(rows).children(note).into_any_element()
    }

    pub(super) fn start_import(&mut self, cx: &mut Context<Self>) {
        if matches!(self.onboarding.import, ImportProgress::Running) {
            return;
        }
        self.onboarding.import = ImportProgress::Running;
        cx.spawn(async move |this, cx| {
            let outcome = cx
                .background_executor()
                .spawn(async { agent::import::import_all().map(|report| report.copied).map_err(|error| format!("{error:#}")) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.onboarding.import = match outcome {
                    Ok(copied) if copied.is_empty() => ImportProgress::Done("Nothing new to import.".into()),
                    Ok(copied) => ImportProgress::Done(format!("Imported {}.", copied.join(", "))),
                    Err(message) => ImportProgress::Failed(format!("Could not import: {message}")),
                };
                this.onboarding.import_available = agent::import::is_needed();
                this.onboarding.agents = Some(super::detect::detect(&this.hub));
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}
