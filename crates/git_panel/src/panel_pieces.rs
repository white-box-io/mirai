//! The side view pieces of the Git panel: header, rows, group labels, counts and the empty and loading states.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ui::kit::tokens;

pub(crate) const ROW_HEIGHT: Pixels = px(28.);
/// Buttons and inputs.
pub(crate) const CONTROL_HEIGHT: Pixels = px(28.);
const HEADER_HEIGHT: Pixels = px(38.);

/// The view's name; icon buttons are added after it.
pub(crate) fn side_header(title: &'static str, cx: &App) -> Div {
    let palette = theme::palette(cx);
    h_flex()
        .h(HEADER_HEIGHT)
        .flex_none()
        .pl(px(14.))
        .pr(px(6.))
        .gap(px(2.))
        .items_center()
        .child(div().flex_1().min_w_0().truncate().text_size(tokens::text_ui(cx)).font_weight(FontWeight::MEDIUM).text_color(palette.text).child(title))
}

fn note_column() -> Div {
    v_flex().size_full().items_center().justify_center().gap(px(8.)).p(px(24.))
}

/// The empty and error states: an icon, one line and, when there is something to do, its button.
pub(crate) fn state_note(icon: &'static str, line: impl Into<SharedString>, action: Option<AnyElement>, cx: &App) -> Div {
    let palette = theme::palette(cx);
    note_column()
        .child(ui::mirai_icon(icon).text_color(palette.text_muted))
        .child(div().text_center().text_size(tokens::text_ui(cx)).text_color(palette.text_soft).child(line.into()))
        .children(action)
}

pub(crate) fn loading_note(line: &'static str, cx: &App) -> Div {
    let palette = theme::palette(cx);
    note_column()
        .child(ui::spinner(palette.text_muted))
        .child(div().text_center().text_size(tokens::text_ui(cx)).text_color(palette.text_muted).child(line))
}

/// A 12 px muted label above a group of rows.
pub(crate) fn group_label(text: impl Into<SharedString>, cx: &App) -> Div {
    h_flex().h(ROW_HEIGHT).flex_none().px(px(8.)).items_center().text_size(tokens::text_ui_sm(cx)).text_color(theme::palette(cx).text_muted).child(text.into())
}

/// A count or a hash: plain mono, muted.
pub(crate) fn meta_text(text: impl Into<SharedString>, cx: &App) -> Div {
    div().flex_none().font_family(theme::CODE_FONT).text_size(tokens::text_ui_sm(cx)).text_color(theme::palette(cx).text_muted).child(text.into())
}

/// A clickable row: hover fill, or the selected fill with ink and weight.
pub(crate) fn list_row(id: impl Into<ElementId>, selected: bool, cx: &App) -> Stateful<Div> {
    let palette = theme::palette(cx);
    h_flex()
        .id(id)
        .h(ROW_HEIGHT)
        .w_full()
        .flex_none()
        .px(px(8.))
        .gap(px(8.))
        .items_center()
        .rounded(tokens::radius_md())
        .cursor_pointer()
        .text_size(tokens::text_ui(cx))
        .when(selected, |row| row.bg(palette.active).text_color(palette.text).font_weight(FontWeight::MEDIUM))
        .when(!selected, |row| row.text_color(palette.text_soft).hover(move |style| style.bg(palette.hover)))
}
