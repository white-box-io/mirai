//! How the pull request page looks: what to send on the left, the picked log or comment on the right, the word and
//! the send button at the foot.

use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::Input;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::items::{Feedback, FeedbackItem};
use crate::MmwmWindow;
use crate::kit::{Sound, ghost_button, ink_button, outline_button, play, plural, state_note};
use crate::look;
use crate::review::page_header;
use crate::thread::markdown;
use crate::window::regions::Region;

const LIST_WIDTH: Pixels = px(400.);

fn section_head(title: &'static str, count: usize, cx: &App) -> Div {
    h_flex().h(look::NAV_ROW_HEIGHT).flex_none().px(px(16.)).items_center().justify_between().child(look::small(title, cx)).child(look::number(count.to_string(), look::muted(cx), cx))
}

/// (title, second line) of an item.
fn item_lines(feedback: &Feedback, item: FeedbackItem) -> (String, String) {
    match item {
        FeedbackItem::Check(index) => (feedback.failed[index].0.clone(), "Failed check".into()),
        FeedbackItem::Comment(index) => {
            let comment = &feedback.comments[index];
            let place = comment.line.map(|line| format!("{}:{line}", comment.path)).unwrap_or_else(|| comment.path.clone());
            (comment.body.lines().next().unwrap_or_default().to_string(), format!("{}  {place}", comment.author))
        }
    }
}

impl MmwmWindow {
    pub(crate) fn render_pull_request_page(&mut self, thread_id: &str, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let title = {
            let hub = self.hub.read();
            hub.thread(thread_id).map(crate::data::projects::thread_title).unwrap_or_default()
        };
        let number = self.shown.panel.pr.as_ref().map(|pr| format!("Pull request {}.", pr.number)).unwrap_or_else(|| "Pull request.".into());
        let refresh = ghost_button("mmwm-pr-refresh", "refresh", "Read again", cx).on_click(cx.listener(|this, _, _, cx| {
            play(Sound::Select);
            this.load_pull_request(cx);
        }));
        let header = page_header(look::two_tone(number, title, look::TEXT_READING, cx), refresh, self.back_to_thread(thread_id, cx), cx);
        let state = &self.pull_request;
        let body = match (&state.feedback, &state.problem) {
            (_, Some(problem)) => {
                let again = outline_button("mmwm-pr-again", "Try again", cx).on_click(cx.listener(|this, _, _, cx| this.load_pull_request(cx)));
                state_note("triangle-alert", problem.clone(), Some(again), cx).into_any_element()
            }
            (None, None) if state.loading => state_note("loader", "Reading GitHub", None, cx).into_any_element(),
            (None, None) => {
                let back_to = thread_id.to_string();
                let back = outline_button("mmwm-pr-none-back", "Back to the thread", cx).on_click(cx.listener(move |this, _, window, cx| this.open_thread(back_to.clone(), window, cx)));
                state_note("git-pull-request", "This thread has no pull request.", Some(back), cx).into_any_element()
            }
            (Some(feedback), None) => h_flex().flex_1().min_h_0().w_full().items_stretch().child(self.feedback_list(feedback, cx)).child(self.feedback_detail(feedback, cx)).into_any_element(),
        };
        let foot = state.feedback.as_ref().filter(|feedback| !feedback.items().is_empty()).map(|feedback| self.feedback_foot(thread_id, feedback, cx));
        v_flex().size_full().child(header).child(body).children(foot)
    }

    fn feedback_list(&self, feedback: &Feedback, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let checks: Vec<AnyElement> = (0..feedback.failed.len()).map(|index| self.feedback_row(feedback, FeedbackItem::Check(index), cx)).collect();
        let comments: Vec<AnyElement> = (0..feedback.comments.len()).map(|index| self.feedback_row(feedback, FeedbackItem::Comment(index), cx)).collect();
        let passed = feedback.passed.iter().map(|name| {
            h_flex().h(look::ROW_HEIGHT).px(px(16.)).gap(px(8.)).items_center().child(ui::mirai_icon("check").text_color(look::green(cx))).child(div().text_color(look::muted(cx)).truncate().child(name.clone()))
        });
        let running = (feedback.pending > 0).then(|| look::small(format!("{} still running", plural(feedback.pending, "check")), cx).px(px(16.)).py(px(8.)));
        v_flex()
            .id("mmwm-pr-list")
            .w(LIST_WIDTH)
            .h_full()
            .flex_none()
            .overflow_y_scroll()
            .border_r_1()
            .border_color(look::hairline(cx))
            .when(!checks.is_empty(), |list| list.child(section_head("Failed checks", checks.len(), cx)).children(checks))
            .when(!comments.is_empty(), |list| list.child(section_head("Comments", comments.len(), cx)).children(comments))
            .when(!feedback.passed.is_empty(), |list| list.child(section_head("Passed", feedback.passed.len(), cx)).children(passed))
            .children(running)
    }

    fn toggle_feedback(&mut self, item: FeedbackItem, cx: &mut Context<Self>) {
        play(Sound::Toggle);
        if !self.pull_request.picked.remove(&item) {
            self.pull_request.picked.insert(item);
        }
        self.redraw(Region::Page, cx);
    }

    fn feedback_row(&self, feedback: &Feedback, item: FeedbackItem, cx: &mut Context<Self>) -> AnyElement {
        let (title, line) = item_lines(feedback, item);
        let shown = self.pull_request.shown == Some(item);
        let hover = look::hover_fill(cx);
        let id = match item {
            FeedbackItem::Check(index) => ("mmwm-pr-check", index),
            FeedbackItem::Comment(index) => ("mmwm-pr-comment", index),
        };
        let tick = Checkbox::new((id.0, id.1 + 10_000)).checked(self.pull_request.picked.contains(&item)).on_click(cx.listener(move |this, _, _, cx| this.toggle_feedback(item, cx)));
        h_flex()
            .id(id)
            .h(px(52.))
            .flex_none()
            .mx(px(8.))
            .px(px(8.))
            .gap(px(8.))
            .items_center()
            .rounded(ui::kit::tokens::radius_md())
            .cursor_pointer()
            .when(shown, |row| row.bg(look::selected_fill(cx)))
            .when(!shown, move |row| row.hover(move |style| style.bg(hover)))
            .child(tick)
            .child(v_flex().flex_1().min_w_0().gap(px(2.)).child(div().truncate().child(title)).child(look::small(line, cx).truncate()))
            .on_click(cx.listener(move |this, _, _, cx| {
                play(Sound::Select);
                this.pull_request.shown = Some(item);
                this.redraw(Region::Page, cx);
            }))
            .into_any_element()
    }

    fn feedback_detail(&self, feedback: &Feedback, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let detail = v_flex().id("mmwm-pr-detail").flex_1().min_w_0().h_full().overflow_y_scroll().p(px(24.)).gap(px(16.));
        let Some(item) = self.pull_request.shown else {
            return detail.items_center().justify_center().child(look::small("Nothing to fix.", cx));
        };
        let (title, line) = item_lines(feedback, item);
        let url = feedback.url.clone();
        let open = outline_button("mmwm-pr-open", "Open on GitHub", cx).on_click(move |_, window, cx| ui::open_in_mirai(&url, window, cx));
        let body = match item {
            FeedbackItem::Check(index) => {
                let log = look::code(feedback.failed[index].1.clone(), look::ink(cx), cx);
                look::card(cx).p(px(12.)).bg(look::soft_fill(cx)).child(log).into_any_element()
            }
            FeedbackItem::Comment(index) => markdown(format!("mmwm-pr-{}-{index}", feedback.number), &feedback.comments[index].body, look::TEXT_READING).into_any_element(),
        };
        let heading = match item {
            FeedbackItem::Check(_) => title,
            FeedbackItem::Comment(index) => format!("{} wrote", feedback.comments[index].author),
        };
        detail
            .child(
                h_flex()
                    .gap(px(12.))
                    .items_center()
                    .child(v_flex().flex_1().min_w_0().gap(px(2.)).child(div().text_size(look::TEXT_READING).font_weight(FontWeight::SEMIBOLD).child(heading)).child(look::small(line, cx)))
                    .child(open),
            )
            .child(body)
    }

    fn feedback_foot(&self, thread_id: &str, feedback: &Feedback, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (picked, all) = (self.pull_request.picked.len(), feedback.items().len());
        let thread_id = thread_id.to_string();
        let send = ink_button("mmwm-pr-send", format!("Send {picked} to the thread"), cx)
            .when(picked == 0, |button| button.opacity(0.4))
            .on_click(cx.listener(move |this, _, window, cx| this.send_feedback(thread_id.clone(), window, cx)));
        let word = v_flex().flex_1().min_w_0().child(Input::new(&self.pull_request.word).appearance(false)).child(look::small("You see the fix in Review before it is pushed.", cx).px(px(12.)));
        h_flex()
            .h(px(64.))
            .flex_none()
            .px(px(12.))
            .gap(px(12.))
            .items_center()
            .border_t_1()
            .border_color(look::hairline(cx))
            .child(word)
            .child(look::number(format!("{picked} of {all} picked"), look::muted(cx), cx))
            .child(send)
    }
}
