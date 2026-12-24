//! The pieces every Settings page is built from, so all pages share one rhythm: a page header, tables with
//! fixed columns, status badges, filter chips and form fields. Sizes follow Zed's settings and Linear's tables.

use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

/// Width of the label column in forms.
pub(crate) const FIELD_LABEL_WIDTH: Pixels = px(168.);
/// Height of one form field row (inputs and selects are 32 tall inside it).
const FIELD_ROW_MIN_HEIGHT: Pixels = px(44.);

/// A heading above a list: the name, then a faint count or note.
pub(crate) fn group_header(title: &str, detail: &str, cx: &App) -> Div {
    let theme = cx.theme();
    h_flex()
        .h(px(24.))
        .gap_2()
        .items_center()
        .px_0p5()
        .child(div().text_size(ui::synara::ui_lg_size(cx)).font_weight(FontWeight::MEDIUM).child(title.to_string()))
        .when(!detail.is_empty(), |row| row.child(div().text_size(ui::synara::ui_xs_size(cx)).text_color(theme.muted_foreground).child(detail.to_string())))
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
