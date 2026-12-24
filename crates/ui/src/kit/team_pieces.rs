//! Shared pieces of the team room (Figma "10 · Team chat plus"): the tones, segmented tabs, soft severity tags,
//! the centred event row between hairlines, tree lines (plain and with rounded elbows) and the typing dots.

use std::rc::Rc;

use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::*;

/// The room's colours for the current theme: state tones with their soft fills, lines and quiet fills.
pub struct TeamTones {
    /// Borders, hairlines and tree lines (#EDEDED on white).
    pub line: Hsla,
    /// Small boxed pieces: the changes row, snippets, file chips (#FAFAFA).
    pub card: Hsla,
    /// The segmented tabs' track (#F2F2F2).
    pub track: Hsla,
    pub faint: Hsla,
    pub accent: Hsla,
    pub accent_soft: Hsla,
    pub ok: Hsla,
    pub ok_soft: Hsla,
    pub warn: Hsla,
    pub warn_soft: Hsla,
    pub bad: Hsla,
    pub bad_soft: Hsla,
}

pub fn team_tones(cx: &App) -> TeamTones {
    let theme = cx.theme();
    let dark = theme.mode.is_dark();
    let ink = if dark { white() } else { black() };
    let soft = |color: Hsla| color.opacity(if dark { 0.18 } else { 0.10 });
    TeamTones {
        line: ink.opacity(if dark { 0.10 } else { 0.07 }),
        card: ink.opacity(if dark { 0.04 } else { 0.02 }),
        track: ink.opacity(if dark { 0.07 } else { 0.05 }),
        faint: theme.muted_foreground.opacity(0.75),
        accent: theme.accent_foreground,
        accent_soft: soft(theme.accent_foreground),
        ok: theme.success,
        ok_soft: soft(theme.success),
        warn: theme.warning,
        warn_soft: soft(theme.warning),
        bad: theme.danger,
        bad_soft: soft(theme.danger),
    }
}

/// Called with the index of the segment pressed.
pub type OnSegment = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// Segmented tabs: a track (padding 2, radius 4) with one white segment (1 px line border, radius 3).
/// Each label may carry a mono count ("Changes 60").
pub fn segmented(id: impl Into<SharedString>, segments: &[(String, Option<String>)], active: usize, on_select: OnSegment, cx: &App) -> Div {
    let theme = cx.theme();
    let tones = team_tones(cx);
    let id: SharedString = id.into();
    let mut track = h_flex().flex_none().p(px(2.)).gap(px(2.)).rounded(crate::kit::tokens::radius_md()).bg(tones.track);
    for (index, (label, count)) in segments.iter().enumerate() {
        let selected = index == active;
        let on_select = on_select.clone();
        let segment = h_flex()
            .id(SharedString::from(format!("{id}-{index}")))
            .flex_none()
            .px(px(8.))
            .py(px(3.))
            .gap(px(5.))
            .items_center()
            .rounded(crate::kit::tokens::radius_md())
            .border_1()
            .border_color(if selected { tones.line } else { transparent_black() })
            .when(selected, |segment| segment.bg(theme.background))
            .text_size(crate::kit::scale::TypeStyle::Small.size(cx))
            .font_weight(FontWeight::MEDIUM)
            .text_color(if selected { theme.foreground } else { theme.muted_foreground })
            .cursor_pointer()
            .hover(|style| style.text_color(theme.foreground))
            .child(label.clone())
            .when_some(count.clone(), |segment, count| segment.child(div().font_family(theme.mono_font_family.clone()).text_size(crate::kit::scale::TypeStyle::Caption.size(cx)).text_color(tones.faint).child(count)))
            .on_click(move |_, window, cx| on_select(index, window, cx));
        track = track.child(segment);
    }
    track
}

/// "Must fix" / "Should fix" / "Looks good": fixed width 84, radius 4, padding 3/8, semi-bold 12.
pub fn soft_tag(text: impl Into<SharedString>, color: Hsla, fill: Hsla) -> Div {
    div().w(px(84.)).flex_none().px(px(8.)).py(px(3.)).rounded(crate::kit::tokens::radius_md()).bg(fill).text_color(color).text_size(px(crate::kit::scale::TypeStyle::Small.base_px())).font_weight(FontWeight::SEMIBOLD).text_center().child(text.into())
}

/// An event row: a hairline on each side of a centred block. No box, no buttons.
pub fn event_row(block: impl IntoElement, cx: &App) -> Div {
    let line = team_tones(cx).line;
    let hairline = || div().flex_1().min_w(px(16.)).h(px(1.)).bg(line);
    h_flex().w_full().gap(px(12.)).items_center().child(hairline()).child(v_flex().flex_none().max_w(px(460.)).items_center().gap(px(4.)).child(block)).child(hairline())
}

/// Rows on a tree line: a 1 px left border and 12 px of padding.
pub fn tree_line(rows: Vec<AnyElement>, cx: &App) -> Div {
    v_flex().w_full().border_l_1().border_color(team_tones(cx).line).pl(px(12.)).children(rows)
}

/// One row hanging off a tree line with a rounded elbow (threaded replies). `last` ends the line at the elbow.
/// `elbow_at` is how far down the row the elbow meets it (the middle of the reply's face).
pub fn elbow_row(content: impl IntoElement, last: bool, elbow_at: Pixels, cx: &App) -> Div {
    let line = team_tones(cx).line;
    let rail = div()
        .relative()
        .w(px(22.))
        .flex_none()
        .child(div().absolute().left_0().top_0().w(px(8.)).h(elbow_at + px(1.)).border_l(px(1.5)).border_b(px(1.5)).border_color(line).rounded_bl(px(8.)))
        .when(!last, |rail| rail.child(div().absolute().left_0().top_0().bottom_0().w(px(1.5)).bg(line)));
    h_flex().w_full().items_stretch().child(rail).child(div().flex_1().min_w_0().pt(px(6.)).child(content))
}

/// The typing pill: three dots fading out, 37×17, radius 10.
pub fn typing_dots(cx: &App) -> Div {
    let theme = cx.theme();
    let tones = team_tones(cx);
    let dot = |opacity: f32| div().size(px(5.)).rounded_full().bg(theme.muted_foreground.opacity(opacity));
    h_flex().flex_none().w(px(37.)).h(px(17.)).rounded(px(10.)).bg(tones.track).justify_center().items_center().gap(px(3.)).child(dot(1.0)).child(dot(0.6)).child(dot(0.3))
}

use gpui_kit::prelude::FluentBuilder as _;
