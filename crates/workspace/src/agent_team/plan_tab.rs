//! The Plan tab: every member's plan steps in one place. A summary ("5 of 11 done", a segmented bar, the legend),
//! then each member between hairlines with its steps on a tree line; the step being worked on is tinted.
//! The steps are the plan each member's agent keeps (its plan/todo updates).

use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use team::Team;
use ui::kit::team_avatar::{member_colors, team_avatar as avatar};
use ui::kit::team_pieces::{team_tones, tree_line};

use super::room_view::room_column;
use super::{icon, model_label};
use crate::MiraiWindow;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum StepState {
    Done,
    Working,
    Todo,
}

pub(super) fn step_state(status: &str) -> StepState {
    match status {
        "completed" | "done" => StepState::Done,
        "in_progress" | "in-progress" | "working" => StepState::Working,
        _ => StepState::Todo,
    }
}

struct MemberPlan {
    name: String,
    hue: f32,
    model: String,
    steps: Vec<(String, StepState)>,
}

/// (done, working, to do) over all steps.
fn counts(plans: &[MemberPlan]) -> (usize, usize, usize) {
    plans.iter().flat_map(|plan| plan.steps.iter()).fold((0, 0, 0), |(done, working, todo), (_, state)| match state {
        StepState::Done => (done + 1, working, todo),
        StepState::Working => (done, working + 1, todo),
        StepState::Todo => (done, working, todo + 1),
    })
}

impl MiraiWindow {
    pub(super) fn render_plan_tab(&self, team: &Team, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let tones = team_tones(cx);
        let mono = theme.mono_font_family.clone();
        let (plans, updated) = {
            let hub = self.hub.read();
            let mut newest = 0u64;
            let plans: Vec<MemberPlan> = team
                .active_members()
                .map(|member| {
                    let thread = hub.thread(&member.thread_id);
                    if let Some(at) = thread.and_then(|thread| thread.last_active_at.duration_since(std::time::UNIX_EPOCH).ok()) {
                        newest = newest.max(at.as_secs());
                    }
                    let steps = thread.map(|thread| thread.plan.iter().map(|(step, status)| (step.clone(), step_state(status))).collect()).unwrap_or_default();
                    MemberPlan { name: member.name.clone(), hue: member.hue, model: model_label(&hub, member), steps }
                })
                .collect();
            (plans, agent::thread::time_label(newest).unwrap_or_default())
        };
        let (done, working, todo) = counts(&plans);
        let total = done + working + todo;
        let summary = h_flex()
            .w_full()
            .items_baseline()
            .gap(px(8.))
            .child(div().text_size(ui::kit::scale::TypeStyle::Display.size(cx)).font_weight(FontWeight::SEMIBOLD).child(done.to_string()))
            .child(div().text_size(ui::kit::scale::TypeStyle::Title.size(cx)).text_color(theme.muted_foreground).child(format!("of {total} done")))
            .child(div().flex_1())
            .child(div().font_family(mono.clone()).text_size(ui::kit::scale::TypeStyle::Caption.size(cx)).text_color(tones.faint).child(format!("updated {updated}")));
        let segment = |color: Hsla| div().flex_1().h(px(4.)).rounded(ui::kit::tokens::radius_xs()).bg(color);
        let mut bar = h_flex().w_full().gap(px(4.));
        for _ in 0..done {
            bar = bar.child(segment(tones.ok));
        }
        for _ in 0..working {
            bar = bar.child(segment(tones.accent));
        }
        for _ in 0..todo {
            bar = bar.child(segment(tones.line));
        }
        let legend = h_flex()
            .gap(px(12.))
            .font_family(mono.clone())
            .text_size(ui::kit::scale::TypeStyle::Caption.size(cx))
            .child(div().text_color(tones.ok).child(format!("{done} done")))
            .child(div().text_color(tones.accent).child(format!("{working} working")))
            .child(div().text_color(tones.faint).child(format!("{todo} to do")));
        let mut column = room_column().gap(px(10.)).child(summary).when(total > 0, |column| column.child(bar)).child(legend);
        for plan in &plans {
            column = column.child(div().w_full().h(px(1.)).bg(tones.line).my(px(8.))).child(self.render_member_plan(plan, cx));
        }
        div().id("team-plan").size_full().overflow_y_scrollbar().child(column)
    }

    fn render_member_plan(&self, plan: &MemberPlan, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let tones = team_tones(cx);
        let mono = theme.mono_font_family.clone();
        let finished = plan.steps.iter().filter(|(_, state)| *state == StepState::Done).count();
        let head = h_flex()
            .w_full()
            .gap(px(8.))
            .items_center()
            .child(avatar(&plan.name, plan.hue, px(24.), cx))
            .child(div().text_size(ui::kit::scale::TypeStyle::Body.size(cx)).font_weight(FontWeight::SEMIBOLD).text_color(member_colors(plan.hue, cx).name).child(plan.name.clone()))
            .child(div().font_family(mono.clone()).text_size(ui::kit::scale::TypeStyle::Caption.size(cx)).text_color(tones.faint).child(plan.model.clone()))
            .child(div().flex_1())
            .child(div().font_family(mono.clone()).text_size(ui::kit::scale::TypeStyle::Caption.size(cx)).text_color(theme.muted_foreground).child(if plan.steps.is_empty() { "no plan yet".to_string() } else { format!("{finished} of {}", plan.steps.len()) }));
        let rows: Vec<AnyElement> = plan
            .steps
            .iter()
            .map(|(step, state)| {
                let (glyph, glyph_color) = match state {
                    StepState::Done => ("check", tones.ok),
                    StepState::Working => ("clock", tones.accent),
                    StepState::Todo => ("circle", tones.faint),
                };
                h_flex()
                    .w_full()
                    .px(px(8.))
                    .py(px(5.))
                    .gap(px(8.))
                    .items_center()
                    .rounded(ui::kit::tokens::radius_md())
                    .when(*state == StepState::Working, |row| row.bg(tones.accent_soft))
                    .child(icon(glyph, 13., glyph_color))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(ui::kit::scale::TypeStyle::Title.size(cx))
                            .when(*state == StepState::Done, |text| text.text_color(theme.muted_foreground))
                            .when(*state == StepState::Working, |text| text.font_weight(FontWeight::SEMIBOLD))
                            .child(step.clone()),
                    )
                    .when(*state == StepState::Working, |row| row.child(div().font_family(mono.clone()).text_size(ui::kit::scale::TypeStyle::Caption.size(cx)).text_color(tones.accent).child("working")))
                    .into_any_element()
            })
            .collect();
        v_flex().w_full().gap(px(6.)).child(head).when(!rows.is_empty(), |column| column.child(div().pl(px(11.)).child(tree_line(rows, cx))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[core::prelude::v1::test]
    fn step_statuses_map_to_states() {
        assert!(step_state("completed") == StepState::Done);
        assert!(step_state("in_progress") == StepState::Working);
        assert!(step_state("pending") == StepState::Todo);
    }
}
