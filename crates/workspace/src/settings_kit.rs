//! The pieces every Settings page is built from, so all pages share one rhythm: a page header, tables with
//! fixed columns, status badges, filter chips and form fields. Sizes follow Zed's settings and Linear's tables.

use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

/// Width of the label column in forms.
pub(crate) const FIELD_LABEL_WIDTH: Pixels = px(168.);
/// Height of one form field row (inputs and selects are 32 tall inside it).
const FIELD_ROW_MIN_HEIGHT: Pixels = px(44.);

/// Height of every button, select, stepper, segmented control and text field on a settings page.
pub(crate) const CONTROL_HEIGHT: Pixels = px(28.);

/// The frame of a segmented control; put `segment`s in it.
pub(crate) fn segment_track(cx: &App) -> Div {
    let palette = ::theme::palette(cx);
    h_flex()
        .flex_none()
        .h(CONTROL_HEIGHT)
        .p(px(2.))
        .gap(px(2.))
        .items_center()
        .bg(palette.field)
        .border_1()
        .border_color(palette.line)
        .rounded(ui::kit::tokens::radius_md())
}

/// One choice of a segmented control: a background step and ink when chosen. Add the label and `on_click`.
pub(crate) fn segment(id: impl Into<ElementId>, chosen: bool, cx: &App) -> Stateful<Div> {
    let palette = ::theme::palette(cx);
    h_flex()
        .id(id)
        .h_full()
        .px(px(10.))
        .gap(px(6.))
        .items_center()
        .justify_center()
        .rounded(ui::kit::tokens::corner(5.))
        .text_size(ui::kit::tokens::text_ui(cx))
        .cursor_pointer()
        .when(chosen, |tile| tile.bg(palette.active).text_color(palette.text).font_weight(FontWeight::MEDIUM))
        .when(!chosen, |tile| tile.text_color(palette.text_muted).hover(move |style| style.bg(palette.hover)))
}

/// An empty list: an icon, one line and the button that fills it.
pub(crate) fn empty_list(icon_name: &'static str, line: impl Into<SharedString>, action: Option<AnyElement>, cx: &App) -> Div {
    let palette = ::theme::palette(cx);
    v_flex()
        .w_full()
        .px(px(16.))
        .py(px(28.))
        .gap(px(8.))
        .items_center()
        .text_center()
        .border_1()
        .border_dashed()
        .border_color(palette.line_strong)
        .rounded(ui::kit::accounts::card_radius())
        .child(ui::mirai_icon(icon_name).text_color(palette.text_muted))
        .child(div().text_size(ui::kit::tokens::text_ui(cx)).text_color(palette.text_soft).child(line.into()))
        .children(action)
}

/// The box that holds list rows: a faint lift off the page, a soft border, rows inset by 4 px.
pub(crate) fn table(cx: &App) -> Div {
    ui::kit::settings::settings_card_frame(cx).p_1()
}

/// How a status badge is coloured.
#[derive(Clone, Copy)]
pub(crate) enum Tone {
    Good,
    Busy,
    Warn,
    Bad,
}

/// Quiet state text, no dot and no pill: muted for good and busy, warning or danger colour only when it matters.
pub(crate) fn status_badge(label: impl Into<SharedString>, tone: Tone, cx: &App) -> Div {
    let line_tone = match tone {
        Tone::Good | Tone::Busy => ui::kit::settings::LineTone::Muted,
        Tone::Warn => ui::kit::settings::LineTone::Warning,
        Tone::Bad => ui::kit::settings::LineTone::Danger,
    };
    ui::kit::settings::status_text(label, line_tone, cx).flex_none().max_w(px(200.))
}

/// A filter chip: quiet when off; when on, tinted with the accent and an accent border (not a solid fill).
pub(crate) fn filter_chip(id: impl Into<SharedString>, label: String, count: Option<usize>, selected: bool, cx: &App) -> Stateful<Div> {
    let theme = cx.theme();
    h_flex()
        .id(id.into())
        .h(px(26.))
        .px_2p5()
        .gap_1p5()
        .items_center()
        .rounded_full()
        .border_1()
        .text_xs()
        .cursor_pointer()
        .when(selected, |chip| chip.bg(theme.primary.opacity(0.14)).border_color(theme.primary.opacity(0.6)).text_color(theme.foreground))
        .when(!selected, |chip| chip.border_color(theme.border).text_color(theme.muted_foreground).hover(|style| style.bg(theme.list_hover).text_color(theme.foreground)))
        .child(label)
        .when_some(count, |chip, count| chip.child(div().text_color(theme.muted_foreground).child(count.to_string())))
}

/// One form line: label (and hint) in a fixed column, the control filling the rest.
pub(crate) fn field(label: &str, hint: &str, control: impl IntoElement, cx: &App) -> Div {
    let theme = cx.theme();
    h_flex()
        .w_full()
        .flex_wrap()
        .min_h(FIELD_ROW_MIN_HEIGHT)
        .gap_x_4()
        .gap_y_1()
        .items_center()
        .child(
            v_flex()
                .w(FIELD_LABEL_WIDTH)
                .flex_none()
                .gap_0p5()
                .child(div().text_size(ui::synara::ui_size(cx)).child(label.to_string()))
                .when(!hint.is_empty(), |column| column.child(div().text_size(ui::kit::scale::TypeStyle::Small.size(cx)).text_color(theme.muted_foreground).child(hint.to_string()))),
        )
        .child(div().flex_1().min_w(px(200.)).child(control))
}

/// A quiet line for an empty table, centred, with room to breathe.
pub(crate) fn empty_state(text: &str, cx: &App) -> Div {
    div().w_full().py_6().flex().justify_center().text_sm().text_color(cx.theme().muted_foreground).child(text.to_string())
}
