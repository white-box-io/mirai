//! Step 2: one cell per Mirai agent with its status, a switch for the ones Mirai has an account for,
//! "Sign in" for a program that is here but has no account, and a setup link for missing ones.

use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::detect::{AgentRow, AgentState, summarize};
use super::logic::{capitalize, number_word};
use super::screen::{ButtonSpec, Screen};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::Disableable as _;
use super::tokens::{BREAKPOINT_SM, BREAKPOINT_XL, hairline, live_color, SECTION_PADDING_X};
use super::Action;
use crate::MiraiWindow;

const CELL_HEIGHT: f32 = 176.;
const STATUS_BAR_HEIGHT: f32 = 44.;

impl MiraiWindow {
    pub(super) fn agents_screen(&mut self, number: String, window: &Window, cx: &mut Context<Self>) -> Screen {
        let rows = self.onboarding.agents.as_deref().unwrap_or(&[]);
        let ready = summarize(rows).connected;
        let statement = match ready {
            0 => "Set up the ones you use".to_string(),
            1 => "One is ready on this computer".to_string(),
            count => format!("{} are ready on this computer", capitalize(&number_word(count))),
        };
        let mut screen = Screen::new(
            "Bring your agents.",
            statement,
            "Mirai runs the agents installed here, each with its own login, models and limits. Sign in to any that need it, or set up the rest later from Settings.",
        );
        screen.number = Some(number);
        screen.secondary = Some(ButtonSpec::outline("Back", Action::Back));
        screen.primary = Some(ButtonSpec::primary("Continue", Action::Next));
        screen.stage = Some(self.agents_stage(window, cx));
        screen
    }

    fn agents_stage(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let rows = self.onboarding.agents.as_deref().unwrap_or(&[]);
        let columns = grid_columns(f32::from(window.viewport_size().width));
        let dark = theme::is_dark(cx);
        let cells: Vec<AnyElement> = rows.iter().enumerate().map(|(index, row)| self.agent_cell(index, row, dark, cx)).collect();
        let mut grid = v_flex();
        let mut pending = cells.into_iter().peekable();
        while pending.peek().is_some() {
            let mut row = h_flex().h(px(CELL_HEIGHT)).mt(px(-1.));
            for _ in 0..columns {
                row = match pending.next() {
                    Some(cell) => row.child(cell),
                    None => row.child(div().flex_1().min_w_0()),
                };
            }
            grid = grid.child(row);
        }
        v_flex().min_h_full().child(self.agents_status_bar(rows, cx)).child(grid).into_any_element()
    }

    fn agents_status_bar(&self, rows: &[AgentRow], cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let summary = summarize(rows);
        let text = format!("{} connected \u{00B7} {} need sign-in \u{00B7} {} not installed", summary.connected, summary.needs_sign_in, summary.not_installed);
        let size = ui::synara::ui_size(cx);
        h_flex()
            .w_full()
            .h(px(STATUS_BAR_HEIGHT))
            .flex_none()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .px(px(SECTION_PADDING_X))
            .border_b_1()
            .border_color(hairline(cx))
            .bg(theme.background)
            .text_size(size)
            .text_color(theme.muted_foreground)
            .child(text)
            .child(
                h_flex()
                    .id("onboarding-redetect")
                    .gap(px(6.))
                    .items_center()
                    .cursor_pointer()
                    .text_color(theme.foreground.opacity(0.7))
                    .hover(move |button| button.text_color(theme.foreground))
                    .child(ui::mirai_icon("refresh").size(px(14.)))
                    .child("Re-detect")
                    .on_click(cx.listener(|this, _, window, cx| this.onboarding_do(Action::Redetect, window, cx))),
            )
            .into_any_element()
    }

    fn agent_cell(&self, index: usize, row: &AgentRow, dark: bool, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let installed = matches!(row.state, AgentState::Connected | AgentState::NeedsSignIn | AgentState::Disabled);
        let enabled = row.state != AgentState::Disabled;
        let lit = installed && enabled;
        let background = if lit {
            theme.popover
        } else {
            let tint = if dark { white() } else { black() };
            theme.background.blend(tint.opacity(0.03))
        };
        let glyph = img(self.onboarding.artwork.glyph(row.family.key, dark)).size(px(28.)).flex_none().opacity(if lit { 1. } else { 0.55 });
        let switchable = matches!(row.state, AgentState::Connected | AgentState::Disabled);
        let toggle = Switch::new(SharedString::from(format!("onboarding-switch-{}", row.family.key)))
            .checked(row.state == AgentState::Connected)
            .disabled(!switchable)
            .when(switchable, |toggle| toggle.on_click(cx.listener(move |this, _, window, cx| this.onboarding_do(Action::ToggleAgent(index), window, cx))));

        let (label, dot) = match row.state {
            AgentState::Connected => ("Connected", live_color(cx)),
            AgentState::NeedsSignIn => ("Needs sign-in", theme.warning),
            AgentState::NotInstalled => ("Not installed", theme.muted_foreground.opacity(0.4)),
            AgentState::Disabled => ("Disabled", theme.muted_foreground.opacity(0.4)),
        };
        let name = div().truncate().text_size(ui::synara::ui_lg_size(cx)).text_color(if lit { theme.foreground } else { theme.foreground.opacity(0.6) }).child(row.family.name);
        let status = h_flex()
            .gap(px(6.))
            .items_center()
            .text_size(ui::synara::ui_sm_size(cx))
            .text_color(dot)
            .child(label);
        let action = h_flex().h(px(24.)).items_center().children(self.agent_action(row, cx));

        v_flex()
            .flex_1()
            .min_w_0()
            .h(px(CELL_HEIGHT))
            .ml(px(-1.))
            .p(px(24.))
            .justify_between()
            .border_1()
            .border_color(hairline(cx))
            .bg(background)
            .child(h_flex().items_start().justify_between().gap(px(12.)).child(glyph).child(toggle))
            .child(v_flex().gap(px(4.)).child(name).child(status).child(action))
            .into_any_element()
    }

    fn agent_action(&self, row: &AgentRow, cx: &mut Context<Self>) -> Option<AnyElement> {
        let theme = cx.theme().clone();
        match row.state {
            AgentState::NeedsSignIn => Some(
                div()
                    .id(format!("onboarding-sign-in-{}", row.family.key))
                    .h(px(24.))
                    .px(px(10.))
                    .flex()
                    .items_center()
                    .rounded(ui::kit::tokens::radius_md())
                    .bg(theme.primary)
                    .text_color(theme.primary_foreground)
                    .text_size(ui::synara::ui_xs_size(cx))
                    .cursor_pointer()
                    .hover(move |button| button.bg(theme.primary.opacity(0.9)))
                    .child("Sign in")
                    .on_click(cx.listener(|this, _, window, cx| this.onboarding_do(Action::OpenAccounts, window, cx)))
                    .into_any_element(),
            ),
            AgentState::NotInstalled => {
                let url = row.family.setup_url;
                Some(
                    h_flex()
                        .id(format!("onboarding-setup-{}", row.family.key))
                        .gap(px(2.))
                        .items_center()
                        .text_size(ui::synara::ui_sm_size(cx))
                        .text_color(live_color(cx))
                        .cursor_pointer()
                        .hover(|link| link.opacity(0.75))
                        .child("Set up")
                        .child(ui::mirai_icon("chevron-right").size(px(12.)))
                        .on_click(cx.listener(move |this, _, window, cx| this.onboarding_do(Action::OpenUrl(url), window, cx)))
                        .into_any_element(),
                )
            }
            AgentState::Connected | AgentState::Disabled => None,
        }
    }
}

/// `grid-cols-2 sm:grid-cols-3 xl:grid-cols-5` by window width.
fn grid_columns(window_width: f32) -> usize {
    if window_width >= BREAKPOINT_XL {
        5
    } else if window_width >= BREAKPOINT_SM {
        3
    } else {
        2
    }
}
