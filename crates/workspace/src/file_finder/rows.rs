//! The one look of the command-style pickers (quick open, encoding, recent projects, issues): 30 px rows with a
//! 16 px icon, the name, a muted detail and plain mono shortcuts.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::command::Command;
use gpui_kit::component::kbd::Kbd;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ui::kit::tokens::{corner, text_ui, text_ui_sm};

use super::*;

/// The palette inside its dialog; the radius makes the list's rows come out at 7 px.
pub(crate) fn picker_command(command: Command) -> Command {
    command.bordered(false).rounded(corner(11.)).max_h(px(360.))
}

/// One row's content. The list adds its own padding, so this comes out 30 px high.
pub(crate) fn picker_row(cx: &App) -> Div {
    gpui_kit::component::h_flex().flex_1().min_w_0().h(px(20.)).gap(px(10.)).items_center().text_size(text_ui(cx))
}

pub(crate) fn row_icon(name: &'static str, cx: &App) -> gpui_kit::component::Icon {
    ui::mirai_icon(name).text_color(::theme::palette(cx).text_muted)
}

/// The quiet, truncated second part of a row.
pub(crate) fn row_detail(text: impl Into<SharedString>, cx: &App) -> Div {
    div().flex_1().min_w_0().truncate().text_size(text_ui_sm(cx)).text_color(::theme::palette(cx).text_muted).child(text.into())
}

/// Shortcuts, line numbers and other trailing facts.
pub(crate) fn row_mono(text: impl Into<SharedString>, cx: &App) -> Div {
    div().flex_none().font_family(cx.theme().mono_font_family.clone()).text_size(px(11.5)).text_color(::theme::palette(cx).text_muted).child(text.into())
}

/// The "nothing matches" and loading line.
pub(crate) fn note_line(message: impl Into<SharedString>, cx: &App) -> Div {
    div().w_full().py(px(12.)).flex().justify_center().text_size(text_ui(cx)).text_color(::theme::palette(cx).text_muted).child(message.into())
}

/// What the prefixes do, under the file list.
pub(super) fn prefix_hints(cx: &App) -> Div {
    let palette = ::theme::palette(cx);
    gpui_kit::component::h_flex()
        .h(px(30.))
        .px(px(16.))
        .gap(px(16.))
        .items_center()
        .border_t_1()
        .border_color(palette.menu_line)
        .children(["> commands", ": line", "@ symbol", "# project"].map(|hint| row_mono(hint, cx)))
}

pub(super) fn file_row(hit: &Hit, cx: &App) -> impl IntoElement + use<> {
    picker_row(cx).child(row_icon("file", cx)).child(bold_matches(&hit.name, &hit.name_positions)).child(row_detail(hit.folder.clone(), cx))
}

pub(super) fn command_row(label: &'static str, key: Option<SharedString>, positions: &[usize], cx: &App) -> impl IntoElement + use<> {
    let keys = key.map(|key| keymap::keystrokes_of(&key).iter().map(Kbd::format).collect::<Vec<_>>().join(" ")).unwrap_or_default();
    picker_row(cx)
        .child(div().flex_1().min_w_0().child(bold_matches(label, positions)))
        .when(!keys.is_empty(), |row| row.child(row_mono(keys, cx)))
}

pub(super) fn symbol_row(symbol: &Symbol, positions: &[usize], cx: &App) -> impl IntoElement + use<> {
    picker_row(cx)
        .pl(px(f32::from(symbol.depth) * 10.))
        .child(bold_matches(&symbol.name, positions))
        .child(row_detail(symbol.kind, cx))
        .child(row_mono(symbol.line.to_string(), cx))
}

pub(super) fn task_row(task: &TaskRow, positions: &[usize], cx: &App) -> impl IntoElement + use<> {
    picker_row(cx)
        .child(bold_matches(&task.label, positions))
        .child(row_detail(task.detail.clone(), cx))
        .when(task.default_build, |row| row.child(div().flex_none().text_size(text_ui_sm(cx)).text_color(::theme::palette(cx).text_muted).child("default build")))
}

pub(super) fn text_row(text: String, cx: &App) -> impl IntoElement + use<> {
    picker_row(cx).child(div().flex_1().min_w_0().truncate().child(text))
}
