//! The shown account's models, or why there are none: another account, a login, a failed or a still opening session.

use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use hub::HubCall;

use super::ModelPicker;
use super::data::{ThreadModels, matching_models};
use crate::session_chips::model_label;

fn quiet_line(text: impl Into<SharedString>, cx: &App) -> Div {
    div().px(px(16.)).py(px(12.)).text_size(ui::kit::scale::TypeStyle::Small.size(cx)).text_color(cx.theme().muted_foreground).child(text.into())
}

/// A small outlined button for the one thing you can do here.
fn action(id: &'static str, label: impl Into<SharedString>, cx: &App) -> Stateful<Div> {
    let theme = cx.theme();
    let hover = theme.foreground.opacity(0.05);
    div()
        .id(id)
        .mx(px(16.))
        .h(px(28.))
        .px(px(12.))
        .flex()
        .items_center()
        .border_1()
        .border_color(theme.foreground.opacity(0.16))
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .child(label.into())
}

fn with_action(note: Div, button: Stateful<Div>) -> AnyElement {
    v_flex().child(note).child(h_flex().child(button)).into_any_element()
}

impl ModelPicker {
    pub(super) fn render_models(&mut self, data: &ThreadModels, shown_account: &str, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let query = self.query(cx);
        let rows = if shown_account != data.current_agent_id {
            self.shown_model_ids.clear();
            vec![self.other_account(data, shown_account, cx)]
        } else if data.needs_sign_in {
            self.shown_model_ids.clear();
            vec![self.sign_in_needed(&data.current_agent_id, cx)]
        } else if !data.models.is_empty() {
            self.model_rows(data, &query, cx)
        } else if self.thread_id().is_none() {
            self.shown_model_ids.clear();
            vec![quiet_line("This account's models show after its first session. Until then it uses its own default.", cx).into_any_element()]
        } else if data.has_session {
            let name = data.model.clone().unwrap_or_else(|| "Default".into());
            vec![div().px(px(16.)).pt(px(14.)).child(name).into_any_element(), quiet_line("This agent offers no other models.", cx).into_any_element()]
        } else if let Some(error) = data.session_error.clone() {
            vec![self.open_failure(error, cx)]
        } else {
            self.loading_rows(cx)
        };
        v_flex().id("picker-models").flex_1().min_h_0().w_full().py(px(8.)).overflow_y_scroll().track_scroll(&self.scroll).children(rows)
    }

    /// Another account is shown: its models load once the thread is on it.
    fn other_account(&self, data: &ThreadModels, account_id: &str, cx: &mut Context<Self>) -> AnyElement {
        if data.running {
            return quiet_line("This thread is running. Stop it to switch accounts.", cx).into_any_element();
        }
        let account_id = account_id.to_string();
        let button = action("picker-use-account", "Use this account", cx).on_click(cx.listener(move |this, _, _, cx| this.move_to_account(account_id.clone(), cx)));
        with_action(quiet_line("Its models show once you use this account.", cx), button)
    }

    /// The account is not logged in: say so and offer its login.
    fn sign_in_needed(&self, agent_id: &str, cx: &mut Context<Self>) -> AnyElement {
        let (hub, sign_in_id) = (self.hub.clone(), agent_id.to_string());
        let button = action("picker-sign-in", "Sign in", cx).on_click(cx.listener(move |this, _, window, cx| {
            crate::sign_in_needed::start_sign_in(&sign_in_id, &hub, window, cx);
            this.close(window, cx);
        }));
        with_action(quiet_line("Sign in needed. Log in to this account, then restart it in Accounts.", cx), button)
    }

    /// Shown instead of endless loading when the account could not open a session.
    fn open_failure(&self, error: String, cx: &mut Context<Self>) -> AnyElement {
        let (hub, thread_id) = (self.hub.clone(), self.thread_id().map(String::from));
        let note = quiet_line(format!("Could not load models: {error}"), cx).text_color(cx.theme().danger);
        let retry = move |_: &ClickEvent, _: &mut Window, _: &mut App| {
            if let Some(thread_id) = thread_id.clone() {
                hub.send(HubCall::ThreadWarm { thread_id });
            }
        };
        with_action(note, action("picker-retry", "Try again", cx).on_click(retry))
    }

    fn loading_rows(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if let Some(thread_id) = self.thread_id().map(String::from).filter(|_| !self.warmed) {
            self.warmed = true;
            self.hub.send(HubCall::ThreadWarm { thread_id });
        }
        let skeletons = (0..4).map(|index| div().px(px(8.)).child(ui::synara::skeleton_row(index, cx)).into_any_element());
        std::iter::once(quiet_line("Loading models", cx).into_any_element()).chain(skeletons).collect()
    }

    fn model_rows(&mut self, data: &ThreadModels, query: &str, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let shown = matching_models(&data.models, query);
        self.highlight = self.highlight.min(shown.len().saturating_sub(1));
        self.shown_model_ids = shown.iter().map(|(id, _)| id.clone()).collect();
        if shown.is_empty() {
            return vec![quiet_line("No models match.", cx).into_any_element()];
        }
        let marked = !query.is_empty() || self.keyboard_used;
        shown.into_iter().enumerate().map(|(index, model)| self.model_row(data, index, model, marked && index == self.highlight, query.is_empty(), cx)).collect()
    }

    fn model_row(&self, data: &ThreadModels, index: usize, model: &(String, String), highlighted: bool, numbered: bool, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let (model_id, name) = model;
        let is_current = data.model.as_ref() == Some(model_id);
        let note = data.notes.iter().find(|(note_id, _)| note_id == model_id).map(|(_, note)| note.clone()).filter(|note| !note.is_empty());
        let picked = model_id.clone();
        let mono = |text: String| div().flex_none().w(px(12.)).text_right().font_family(theme.mono_font_family.clone()).text_size(ui::kit::scale::TypeStyle::Caption.size(cx)).text_color(theme.muted_foreground).child(text);
        h_flex()
            .id(SharedString::from(format!("picker-model-{model_id}")))
            .min_h(px(if note.is_some() { 52. } else { 40. }))
            .flex_none()
            .px(px(16.))
            .gap(px(12.))
            .items_center()
            .cursor_pointer()
            .when(is_current, |row| row.bg(theme.foreground.opacity(0.08)))
            .when(highlighted && !is_current, |row| row.bg(theme.foreground.opacity(0.05)))
            .hover(|style| style.bg(theme.foreground.opacity(0.05)))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(div().truncate().text_size(ui::kit::scale::TypeStyle::Title.size(cx)).when(is_current, |name| name.font_weight(FontWeight::MEDIUM)).child(model_label(&data.current_provider, model_id, name)))
                    .children(note.map(|note| div().truncate().text_size(ui::kit::scale::TypeStyle::Small.size(cx)).text_color(theme.muted_foreground).child(note))),
            )
            .children(is_current.then(|| ui::mirai_icon("check").size(px(14.)).text_color(theme.foreground)))
            .children((numbered && index < 9).then(|| mono((index + 1).to_string())))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.pick_model(picked.clone(), cx);
                cx.stop_propagation();
                this.close(window, cx);
            }))
            .into_any_element()
    }
}
