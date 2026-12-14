//! The Accounts pages' look: two-tone headings (grey lead, ink sentence), small mono labels,
//! plain bordered cards, thin quota bars. Used by Mirai's settings screens and the gallery.

use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::*;

pub const CARD_RADIUS: Pixels = px(0.);

/// "Accounts. The AI logins Mirai runs your work on." with the lead in grey; wraps like one sentence.
pub fn two_tone(lead: &str, rest: &str, size: Pixels, cx: &App) -> Div {
    let theme = cx.theme();
    let text = format!("{lead} {rest}");
    let grey = HighlightStyle { color: Some(theme.muted_foreground), ..Default::default() };
    div()
        .text_size(size)
        .line_height(size * 1.18)
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.foreground)
        .child(StyledText::new(text).with_highlights(vec![(0..lead.len(), grey)]))
}

/// A small label in the code font: emails, states, numbers.
pub fn mono(text: impl Into<SharedString>, color: Hsla, cx: &App) -> Div {
    let theme = cx.theme();
    div().font_family(theme.mono_font_family.clone()).text_size(crate::synara::ui_xs_size(cx)).text_color(color).child(text.into())
}

/// A white card with a thin border and small corners.
pub fn card(cx: &App) -> Div {
    let theme = cx.theme();
    let dark = theme.mode.is_dark();
    let surface = if dark { theme.background.blend(theme.foreground.opacity(0.035)) } else { theme.background.blend(theme.foreground.opacity(0.025)) };
    let edge = if dark { theme.foreground.opacity(0.12) } else { theme.border };
    v_flex().border_1().border_color(edge).rounded(CARD_RADIUS).bg(surface)
}

/// A 3 px bar, filled to `used` (0..1).
pub fn thin_meter(used: f32, color: Hsla, cx: &App) -> Div {
    let theme = cx.theme();
    div().h(px(3.)).w_full().bg(theme.foreground.opacity(0.07)).child(div().h_full().bg(color).w(relative(used.clamp(0.0, 1.0))))
}

/// The colour of a quota bar: ink until it gets tight, then warning, then danger.
pub fn meter_color(used_percent: f64, cx: &App) -> Hsla {
    let theme = cx.theme();
    if used_percent >= 100.0 {
        theme.danger
    } else if used_percent >= 85.0 {
        theme.warning
    } else {
        theme.foreground
    }
}

/// One figure card: a big number, its name, an optional bar and a small mono hint.
pub fn figure_card(number: String, label: &str, bar: Option<(f32, Hsla)>, hint: String, cx: &App) -> Div {
    let theme = cx.theme();
    card(cx)
        .flex_1()
        .min_w(px(160.))
        .px(px(22.))
        .py(px(20.))
        .gap(px(6.))
        .child(div().text_size(px(28.)).line_height(px(32.)).font_weight(FontWeight::MEDIUM).child(number))
        .child(div().text_size(crate::synara::ui_size(cx)).font_weight(FontWeight::MEDIUM).child(label.to_string()))
        .children(bar.map(|(used, color)| thin_meter(used, color, cx)))
        .child(mono(hint, theme.muted_foreground, cx))
}

/// A section: two-tone title above its content.
pub fn titled_section(lead: &str, rest: &str, content: impl IntoElement, cx: &App) -> Div {
    v_flex().w_full().gap(px(14.)).child(two_tone(lead, rest, px(19.), cx)).child(content)
}

/// Cards two per row on a wide page, one on a narrow page. An odd last card keeps half the width.
pub fn card_grid<Card: IntoElement>(cards: impl IntoIterator<Item = Card>) -> Div {
    let mut items: Vec<AnyElement> = cards.into_iter().map(IntoElement::into_any_element).collect();
    if items.len() % 2 == 1 {
        // Same padding and border as a card, so flex gives it exactly a card's share of the row.
        items.push(div().flex_1().min_w(px(340.)).px(px(18.)).border_1().border_color(transparent_black()).into_any_element());
    }
    h_flex().w_full().flex_wrap().items_stretch().gap_3().children(items)
}

/// "Six of eight free."-style words for small counts.
pub fn count_word(count: usize) -> String {
    const WORDS: [&str; 13] = ["None", "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine", "Ten", "Eleven", "Twelve"];
    WORDS.get(count).map(|word| word.to_string()).unwrap_or_else(|| count.to_string())
}

/// A row that pushes its last children to the right.
pub fn spread_row() -> Div {
    h_flex().w_full().items_center().gap_2()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn small_counts_are_words() {
        assert_eq!(count_word(6), "Six");
        assert_eq!(count_word(12), "Twelve");
        assert_eq!(count_word(40), "40");
    }
}
