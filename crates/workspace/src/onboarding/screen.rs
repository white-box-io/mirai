//! One full-window tour screen, laid out like Synara's `OnboardingScreen`: the numbered two-tone hero,
//! its description and actions, a full-width hairline, then the stage below. The 1200 px column's
//! side guides run from the header to the bottom edge.

use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::Action;
use super::tokens::{COLUMN_MAX_WIDTH, HEADER_HEIGHT, SECTION_PADDING_X, hairline};
use crate::MiraiWindow;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ButtonKind {
    Primary,
    Outline,
    Ghost,
}

pub(super) struct ButtonSpec {
    pub label: SharedString,
    pub action: Action,
    pub kind: ButtonKind,
    pub disabled: bool,
    /// Primary buttons show the Enter glyph, since Enter triggers them.
    pub enter_hint: bool,
}

impl ButtonSpec {
    pub(super) fn primary(label: impl Into<SharedString>, action: Action) -> Self {
        Self { label: label.into(), action, kind: ButtonKind::Primary, disabled: false, enter_hint: true }
    }

    pub(super) fn outline(label: impl Into<SharedString>, action: Action) -> Self {
        Self { label: label.into(), action, kind: ButtonKind::Outline, disabled: false, enter_hint: false }
    }

    pub(super) fn ghost(label: impl Into<SharedString>, action: Action) -> Self {
        Self { label: label.into(), action, kind: ButtonKind::Ghost, disabled: false, enter_hint: false }
    }

    pub(super) fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// Synara's capsule button, `size="lg"`: 36 px high, 13 px side padding, 1 px border.
fn capsule_button(index: usize, spec: ButtonSpec, cx: &mut Context<MiraiWindow>) -> Stateful<Div> {
    let theme = cx.theme().clone();
    let action = spec.action;
    let hint_size = ui::synara::ui_sm_size(cx);
    let (background, text, border, hover_background) = match spec.kind {
        ButtonKind::Primary => (theme.primary, theme.primary_foreground, gpui_kit::transparent_black(), theme.primary.opacity(0.9)),
        ButtonKind::Outline => (theme.background.opacity(0.7), theme.foreground, theme.border, theme.secondary),
        ButtonKind::Ghost => (gpui_kit::transparent_black(), theme.muted_foreground, gpui_kit::transparent_black(), theme.secondary),
    };
    let button = h_flex()
        .id(SharedString::from(format!("onboarding-button-{index}")))
        .h(px(36.))
        .px(px(13.))
        .gap(px(8.))
        .flex_none()
        .items_center()
        .justify_center()
        .rounded(ui::kit::tokens::button_radius())
        .border_1()
        .border_color(border)
        .bg(background)
        .text_color(text)
        .text_size(ui::synara::ui_size(cx))
        .whitespace_nowrap()
        .child(spec.label)
        .when(spec.enter_hint, |button| button.child(svg().path("icons/corner-down-left.svg").size(hint_size).flex_none().text_color(text.opacity(0.6))));
    if spec.disabled {
        return button.opacity(0.64);
    }
    button
        .cursor_pointer()
        .hover(move |button| button.bg(hover_background).text_color(if spec.kind == ButtonKind::Ghost { theme.foreground } else { text }))
        .on_click(cx.listener(move |this, _, window, cx| this.onboarding_do(action, window, cx)))
}

pub(super) struct Screen {
    /// Two-digit step number above the title; left off on the welcome and last screens.
    pub number: Option<String>,
    pub lead: String,
    pub statement: String,
    pub description: String,
    pub primary: Option<ButtonSpec>,
    pub secondary: Option<ButtonSpec>,
    /// Extra controls beside the actions.
    pub extras: Vec<ButtonSpec>,
    /// Actions sit under the description (hero screens) instead of at the right.
    pub inline_actions: bool,
    /// Right-hand hero content (the final receipt).
    pub aside: Option<AnyElement>,
    pub footnote: Option<AnyElement>,
    pub stage: Option<AnyElement>,
    pub stage_background: Option<Hsla>,
    /// The welcome and ready stages clip; the others scroll.
    pub stage_clips: bool,
}

impl Screen {
    pub(super) fn new(lead: impl Into<String>, statement: impl Into<String>, description: impl Into<String>) -> Self {
        Self {
            number: None,
            lead: lead.into(),
            statement: statement.into(),
            description: description.into(),
            primary: None,
            secondary: None,
            extras: Vec::new(),
            inline_actions: false,
            aside: None,
            footnote: None,
            stage: None,
            stage_background: None,
            stage_clips: false,
        }
    }
}

/// `clamp(2.25rem, 3.4vw, 3rem)`.
fn title_size(window_width: f32) -> f32 {
    (window_width * 0.034).clamp(36., 48.)
}

/// How tall the top section is, so a stage can fit the space left under it.
/// Two title lines, one description line and one row of actions.
pub(super) fn top_section_height(window_width: f32, numbered: bool) -> f32 {
    let number = if numbered { 28. + 16. } else { 0. };
    let title = 2. * title_size(window_width) * 1.08;
    let description = 14. * 1.625;
    let actions = 36. + 6.;
    28. + number + title + 16. + description + 16. + actions + 32. + 1.
}

/// Space the stage has under the header and top section.
pub(super) fn stage_size(window: &Window, numbered: bool) -> (f32, f32) {
    let viewport = window.viewport_size();
    let width = f32::from(viewport.width);
    let height = f32::from(viewport.height) - f32::from(theme::sizes::TITLE_BAR_HEIGHT) - HEADER_HEIGHT - top_section_height(width, numbered);
    (width.min(COLUMN_MAX_WIDTH) - 2., height.max(0.))
}

fn column(cx: &App) -> Div {
    div().w_full().max_w(px(COLUMN_MAX_WIDTH)).border_l_1().border_r_1().border_color(hairline(cx))
}

fn centered(inner: Div) -> Div {
    div().w_full().flex().justify_center().child(inner)
}

fn actions_row(screen: &mut Screen, cx: &mut Context<MiraiWindow>) -> Option<Div> {
    let inline = screen.inline_actions;
    let mut buttons = Vec::new();
    let (primary, secondary) = (screen.primary.take(), screen.secondary.take());
    if inline {
        buttons.extend(primary);
        buttons.extend(secondary);
        buttons.append(&mut screen.extras);
    } else {
        buttons.extend(secondary);
        buttons.append(&mut screen.extras);
        buttons.extend(primary);
    }
    if buttons.is_empty() {
        return None;
    }
    let row = h_flex().flex_none().flex_wrap().items_center().gap(px(8.)).when(inline, |row| row.pt(px(6.)));
    Some(row.children(buttons.into_iter().enumerate().map(|(index, spec)| capsule_button(index, spec, cx))))
}

pub(super) fn render_screen(mut screen: Screen, window: &Window, cx: &mut Context<MiraiWindow>) -> AnyElement {
    let theme = cx.theme().clone();
    let window_width = f32::from(window.viewport_size().width);
    let actions = actions_row(&mut screen, cx);
    let inline = screen.inline_actions;
    let (inline_actions, side_actions) = if inline { (actions, None) } else { (None, actions) };

    let number = screen.number.take().map(|number| div().text_size(ui::kit::scale::TypeStyle::Display.size(cx)).line_height(px(28.)).text_color(theme.foreground.opacity(0.4)).child(number));
    let title = v_flex()
        .text_size(px(title_size(window_width)))
        .line_height(relative(1.08))
        .text_color(theme.foreground)
        .child(div().text_color(theme.foreground.opacity(0.4)).child(screen.lead.clone()))
        .child(div().child(screen.statement.clone()));
    let description = div().max_w(px(640.)).text_size(ui::synara::ui_lg_size(cx)).line_height(relative(1.625)).text_color(theme.muted_foreground).child(screen.description.clone());
    let text_column = v_flex().max_w(px(760.)).min_w_0().gap(px(16.)).children(number).child(title).child(description).children(inline_actions).children(screen.footnote.take());

    let hero = h_flex().flex_wrap().items_end().justify_between().gap_x(px(40.)).gap_y(px(24.)).child(text_column).children(side_actions).children(screen.aside.take());
    let top = centered(column(cx).flex_none().pl(px(SECTION_PADDING_X)).pr(px(SECTION_PADDING_X)).pt(px(28.)).pb(px(32.)).child(hero)).flex_none();

    let divider = div().w_full().h(px(1.)).flex_none().bg(hairline(cx));
    let stage = column(cx)
        .id("onboarding-stage")
        .relative()
        .h_full()
        .when_some(screen.stage_background, |stage, background| stage.bg(background))
        .when(screen.stage_clips, |stage| stage.overflow_hidden())
        .when(!screen.stage_clips, |stage| stage.overflow_y_scroll())
        .children(screen.stage.take());
    let stage_row = div().w_full().flex_1().min_h_0().flex().justify_center().child(stage);

    v_flex().flex_1().min_h_0().child(top).child(divider).child(stage_row).into_any_element()
}
