//! mmwm's colours, sizes and text pieces, all from the v2 palette, so light and dark themes both work.
//! Corners are rounded like the main window's (rows 7, cards 12, the message box as the kit draws it). Colour
//! means state: amber asks you, green is ready or added, red failed or removed, the accent marks focus. The rest
//! is the three grays.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;
use ui::kit::tokens;

use crate::data::thread_status::RowPhase;

pub const TITLE_BAR_HEIGHT: Pixels = px(36.);
pub const SIDEBAR_WIDTH: Pixels = px(264.);
pub const RIGHT_PANEL_WIDTH: Pixels = px(304.);
/// The reading column: the time gutter and the text beside it.
pub const CHAT_WIDTH: Pixels = px(720.);
pub const GUTTER_WIDTH: Pixels = px(72.);
pub const PAGE_HEADER_HEIGHT: Pixels = px(38.);
pub const NAV_ROW_HEIGHT: Pixels = px(30.);
pub const ROW_HEIGHT: Pixels = px(28.);

/// One type scale: headings, questions, reading text, the interface, second lines, and mono for numbers and code.
pub const TEXT_HEADING: Pixels = px(18.);
pub const TEXT_QUESTION: Pixels = px(18.);
pub const TEXT_READING: Pixels = px(14.);
pub const TEXT_UI: Pixels = px(13.);
pub const TEXT_SMALL: Pixels = px(12.);
pub const TEXT_CODE: Pixels = px(12.);
pub const TEXT_NUMBER: Pixels = px(12.);

/// The recessed ground behind the panels.
pub fn shell_bg(cx: &App) -> Hsla {
    theme::palette(cx).recess
}

/// The top bar, the sidebar and the page.
pub fn card_bg(cx: &App) -> Hsla {
    theme::palette(cx).panel
}

/// Cards, the open tab and your message.
pub fn raised(cx: &App) -> Hsla {
    theme::palette(cx).raised
}

/// Dividers and the card's edge.
pub fn hairline(cx: &App) -> Hsla {
    theme::palette(cx).line
}

/// A slightly stronger edge for buttons and boxes.
pub fn box_edge(cx: &App) -> Hsla {
    theme::palette(cx).line_strong
}

pub fn ink(cx: &App) -> Hsla {
    theme::palette(cx).text
}

/// Supporting text.
pub fn text_soft(cx: &App) -> Hsla {
    theme::palette(cx).text_soft
}

pub fn muted(cx: &App) -> Hsla {
    theme::palette(cx).text_muted
}

/// Marks that carry no words (spine ticks, unlit dots). Never for text: it is too light to read.
pub fn dim(cx: &App) -> Hsla {
    theme::palette(cx).text_muted.opacity(0.45)
}

pub fn selected_fill(cx: &App) -> Hsla {
    theme::palette(cx).active
}

pub fn hover_fill(cx: &App) -> Hsla {
    theme::palette(cx).hover
}

/// The recessed fill of blocks inside a panel.
pub fn soft_fill(cx: &App) -> Hsla {
    theme::palette(cx).recess
}

pub fn amber(cx: &App) -> Hsla {
    theme::palette(cx).amber
}

/// Work going on now.
pub fn working(cx: &App) -> Hsla {
    theme::palette(cx).text_soft
}

pub fn green(cx: &App) -> Hsla {
    theme::palette(cx).green
}

pub fn red(cx: &App) -> Hsla {
    theme::palette(cx).red
}

/// Focus and the drop target.
pub fn accent(cx: &App) -> Hsla {
    theme::palette(cx).accent
}

pub fn mono(cx: &App) -> SharedString {
    cx.theme().mono_font_family.clone()
}

/// A thread group's dot: no blue (user's taste), unknown colours gray.
pub fn group_color(color: hub::GroupColor, cx: &App) -> Hsla {
    match color.shown() {
        hub::GroupColor::Ink => ink(cx),
        hub::GroupColor::Green => green(cx),
        hub::GroupColor::Amber => amber(cx),
        hub::GroupColor::Red => red(cx),
        hub::GroupColor::Purple => hsla(0.75, 0.42, 0.6, 1.),
        hub::GroupColor::Gray | hub::GroupColor::Unknown => muted(cx),
    }
}

/// The colour of a thread's ring and state word.
pub fn phase_color(phase: RowPhase, cx: &App) -> Hsla {
    match phase {
        RowPhase::Question => amber(cx),
        RowPhase::Review => green(cx),
        RowPhase::Working => working(cx),
        RowPhase::Failed => red(cx),
        RowPhase::Done | RowPhase::New => muted(cx),
    }
}

/// A card: raised, with a hairline and 12 px corners.
pub fn card(cx: &App) -> Div {
    div().rounded(tokens::radius_2xl()).border_1().border_color(hairline(cx)).bg(raised(cx))
}

/// Mono text at the number size: times, counts, keys.
pub fn number(text: impl Into<SharedString>, color: Hsla, cx: &App) -> Div {
    div().flex_none().font_family(mono(cx)).text_size(TEXT_NUMBER).text_color(color).child(text.into())
}

/// Mono text at the code size: file names, commands, branches.
pub fn code(text: impl Into<SharedString>, color: Hsla, cx: &App) -> Div {
    div().font_family(mono(cx)).text_size(TEXT_CODE).text_color(color).child(text.into())
}

/// A quiet second line.
pub fn small(text: impl Into<SharedString>, cx: &App) -> Div {
    div().text_size(TEXT_SMALL).text_color(muted(cx)).child(text.into())
}

/// "Review. 4 files changed by Claude 02": the lead muted, the rest in ink.
pub fn two_tone(lead: impl Into<SharedString>, rest: impl Into<SharedString>, size: Pixels, cx: &App) -> Div {
    let rest: SharedString = rest.into();
    div()
        .flex()
        .min_w_0()
        .text_size(size)
        .font_weight(FontWeight::SEMIBOLD)
        .child(div().flex_none().text_color(muted(cx)).child(lead.into()))
        .child(div().min_w_0().truncate().text_color(ink(cx)).child(SharedString::from(format!("\u{a0}{rest}"))))
}

/// "+120 −8", each part only when it is not zero.
pub fn plus_minus(added: usize, removed: usize, cx: &App) -> Div {
    div()
        .flex()
        .flex_none()
        .gap(px(6.))
        .children((added > 0).then(|| number(format!("+{added}"), green(cx), cx)))
        .children((removed > 0).then(|| number(format!("−{removed}"), red(cx), cx)))
}
