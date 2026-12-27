//! The chips of the message box: model with its thinking level, access mode, and the folder and branch on the frame.

use super::{CONTROL, GAP, GLYPH, tokens};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::theme::Theme;
use gpui_kit::component::{ActiveTheme as _, Icon, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

const CHIP_TEXT: Pixels = px(12.);
const CONTEXT_CHIP_HEIGHT: Pixels = px(24.);

fn chevron(theme: &Theme) -> Icon {
    crate::mirai_icon("chevron-down").text_color(theme.muted_foreground)
}

/// A quiet chip (`.chip`). `shrinks` lets it give way when the row is narrow (the model chip).
pub fn pill(id: impl Into<ElementId>, shrinks: bool, theme: &Theme) -> Button {
    Button::new(id)
        .ghost()
        .rounded(tokens::button_radius())
        .h(CONTROL)
        .px(tokens::CHIP_PADDING_X)
        .min_w_0()
        .flex_shrink(if shrinks { 1. } else { 0. })
        .text_size(CHIP_TEXT)
        .text_color(theme.popover_foreground)
}

/// The model chip: provider logo, model name, chevron.
pub fn model_chip_content(provider: &str, model: String, loading: bool, theme: &Theme) -> Div {
    let mark = if loading { crate::spinner(theme.muted_foreground).into_any_element() } else { provider_mark(provider, theme) };
    h_flex().min_w_0().gap(GAP).items_center().text_size(CHIP_TEXT).child(mark).child(div().min_w_0().truncate().child(model)).child(chevron(theme))
}

/// The thinking chip: bars, level name (hidden when `compact`), chevron.
pub fn effort_chip_content(levels: &[String], effort: Option<&String>, label: String, compact: bool, theme: &Theme) -> Div {
    h_flex()
        .gap(GAP)
        .items_center()
        .text_size(CHIP_TEXT)
        .child(effort_bars(levels, effort, theme))
        .when(!compact, |row| row.child(div().text_color(theme.muted_foreground).child(label)))
        .child(chevron(theme))
}

/// The access chip: a shield and the mode's name (only its first word when `compact`).
pub fn mode_chip_content(label: String, compact: bool, theme: &Theme) -> Div {
    let shown = if compact { label.split_whitespace().next().unwrap_or(label.as_str()).to_string() } else { label };
    h_flex()
        .gap(GAP)
        .items_center()
        .text_size(CHIP_TEXT)
        .child(crate::mirai_icon("shield").text_color(theme.muted_foreground))
        .child(div().flex_none().whitespace_nowrap().child(shown))
}

/// The provider's real logo at the standard icon size, else a letter tile.
pub fn provider_mark(provider: &str, theme: &Theme) -> AnyElement {
    crate::brand_icon(provider, GLYPH, theme)
}

/// Tiny effort bars, filled up to the chosen level; muted.
pub fn effort_bars(levels: &[String], chosen: Option<&String>, theme: &Theme) -> Div {
    let chosen_index = chosen.and_then(|effort| levels.iter().position(|level| level == effort));
    let mut bars = h_flex().flex_none().gap(px(2.)).items_end();
    for index in 0..levels.len() {
        let filled = chosen_index.is_some_and(|chosen_index| index <= chosen_index);
        bars = bars.child(div().w(px(2.)).h(px(4. + 2. * index as f32)).rounded(px(1.)).bg(theme.muted_foreground.opacity(if filled { 0.9 } else { 0.3 })));
    }
    bars
}

/// A chip on the blue frame (`.ctxchip`): folder or branch. `caret` when it opens a menu.
pub fn context_chip(id: impl Into<ElementId>, icon: &'static str, label: impl Into<SharedString>, caret: bool, cx: &App) -> Button {
    let palette = theme::palette(cx);
    let content = h_flex()
        .min_w_0()
        .gap(GAP)
        .items_center()
        .child(crate::mirai_icon(icon).text_color(palette.bezel_text))
        .child(div().min_w_0().max_w(px(160.)).truncate().child(label.into()))
        .when(caret, |row| row.child(crate::mirai_icon("chevron-down").text_color(palette.bezel_text.opacity(0.7))));
    Button::new(id)
        .ghost()
        .h(CONTEXT_CHIP_HEIGHT)
        .px(tokens::CHIP_PADDING_X)
        .rounded(tokens::button_radius())
        .text_size(CHIP_TEXT)
        .text_color(palette.bezel_text)
        .hover(move |chip| chip.bg(palette.bezel_hover).text_color(palette.bezel_text))
        .child(content)
}

/// Quiet mono text at the frame's right end ("2 files changed").
pub fn context_note(text: impl Into<SharedString>, cx: &App) -> Div {
    div().flex_none().pr(px(6.)).font_family(cx.theme().mono_font_family.clone()).text_size(CHIP_TEXT).text_color(theme::palette(cx).bezel_text).child(text.into())
}
