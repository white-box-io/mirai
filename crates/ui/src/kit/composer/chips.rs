//! The chips in the control row: model, effort and mode pills.

use super::{CONTROL, GAP, GLYPH, is_compact, tokens};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::theme::Theme;
use gpui_kit::component::{Icon, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

/// Chips: 10 px each side of the content.
const PILL_SIDE: Pixels = tokens::CHIP_PADDING_X;

fn chevron(theme: &Theme) -> Icon {
    crate::mirai_icon("chevron-down").text_color(theme.muted_foreground)
}

/// A square-cornered chip. `tinted` gives it the soft accent fill (the model pill).
pub fn pill(id: impl Into<ElementId>, tinted: bool, theme: &Theme) -> Button {
    Button::new(id)
        .ghost()
        .rounded(tokens::button_radius())
        .h(CONTROL)
        .pl(PILL_SIDE)
        .pr(PILL_SIDE)
        .min_w_0()
        .flex_shrink(if tinted { 1. } else { 0. })
        .text_color(if tinted { theme.foreground } else { theme.muted_foreground })
}

/// The model pill: provider mark, model name, chevron.
pub fn model_chip_content(provider: &str, model: String, loading: bool, theme: &Theme) -> Div {
    let mark = if loading { crate::spinner(theme.muted_foreground).into_any_element() } else { provider_mark(provider, theme) };
    h_flex()
        .min_w_0()
        .gap(GAP)
        .items_center()
        .text_size(px(14.))
        .child(mark)
        .child(div().min_w_0().truncate().text_color(theme.muted_foreground).child(model))
        .child(chevron(theme))
}

/// The effort pill: bars, level name (hidden when the row is narrow), chevron.
pub fn effort_chip_content(levels: &[String], effort: Option<&String>, label: String, theme: &Theme) -> Div {
    h_flex()
        .gap(GAP)
        .items_center()
        .text_size(px(14.))
        .child(effort_bars(levels, effort, theme))
        .when(!is_compact(), |row| row.child(div().text_color(theme.muted_foreground).child(label)))
        .child(chevron(theme))
}

/// The mode pill: lowercase mode word (first word when narrow) in mono xs, chevron.
pub fn mode_chip_content(label: String, theme: &Theme) -> Div {
    let shown = if is_compact() { label.split_whitespace().next().unwrap_or(label.as_str()).to_lowercase() } else { label.to_lowercase() };
    h_flex()
        .gap(GAP)
        .items_center()
        .font_family(theme.mono_font_family.clone())
        .text_xs()
        .child(div().flex_none().whitespace_nowrap().text_color(theme.muted_foreground).child(shown))
        .child(chevron(theme))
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
        bars = bars.child(div().w(px(2.)).h(px(4. + 2. * index as f32)).bg(theme.muted_foreground.opacity(if filled { 0.9 } else { 0.3 })));
    }
    bars
}
