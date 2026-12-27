//! The item card of the Servers, Databases and MCP settings lists, in the Accounts look:
//! name and mono sub line, a state word at the top right, mono key/value lines, then a footer.

use super::accounts::{card, mono, spread_row};
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::*;

const CARD_MIN_WIDTH: f32 = 340.;

/// How the state word reads: quiet for healthy or unknown, danger when something is broken.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum StateTone {
    Quiet,
    Failed,
}

pub struct CardFacts {
    pub name: String,
    pub sub: String,
    pub state: &'static str,
    pub state_tone: StateTone,
    pub lines: Vec<(&'static str, String)>,
    pub note: String,
}

pub fn item_card(facts: CardFacts, actions: impl IntoElement, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let state_color = if facts.state_tone == StateTone::Failed { theme.danger } else { theme.muted_foreground };
    let top = spread_row()
        .items_start()
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap(px(3.))
                .child(div().truncate().text_size(crate::kit::scale::TypeStyle::Title.size(cx)).font_weight(FontWeight::MEDIUM).child(facts.name))
                .child(mono(facts.sub, theme.muted_foreground, cx).truncate()),
        )
        .child(mono(facts.state, state_color, cx));
    let lines = v_flex().w_full().gap(px(6.)).children(facts.lines.into_iter().map(|(label, value)| {
        spread_row().child(mono(label, theme.muted_foreground.opacity(0.7), cx)).child(div().flex_1()).child(div().min_w_0().child(mono(value, theme.foreground, cx).truncate()))
    }));
    let footer = spread_row().child(div().flex_1().min_w_0().child(mono(facts.note, theme.muted_foreground, cx).truncate())).child(h_flex().gap_1().items_center().child(actions));
    card(cx).flex_1().min_w(px(CARD_MIN_WIDTH)).p(px(18.)).gap(px(12.)).child(top).child(lines).child(div().flex_1()).child(footer).into_any_element()
}
