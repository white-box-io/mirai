//! The row of view tabs over the sidebar (`.sidetabs` and `.stab` in the v2 frames): the open view shows its icon
//! and name, the others only their icon, with a small mark when they have something for you.

use super::icon_button::hover_icon;
use super::tabs::{TAB_HEIGHT, raised_tab_fill, tab_row};
use crate::kit::tokens;
use gpui_kit::component::h_flex;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

const ICON_TAB_WIDTH: Pixels = px(32.);

/// The small mark on a view's icon.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TabMark {
    None,
    /// There is something in it (changed files).
    Has,
    /// It waits for you (a question from an agent).
    NeedsYou,
}

/// The 38 px row; add tabs, then `div().flex_1()` and the ⋯ tab.
pub fn side_tab_row(cx: &App) -> Div {
    tab_row(cx)
}

/// One view's tab. Chain `.tooltip(..)` and `.on_click(..)`.
pub fn side_tab(id: &'static str, icon: &'static str, label: &'static str, active: bool, mark: TabMark, cx: &App) -> Stateful<Div> {
    let palette = theme::palette(cx);
    let resting = if active { palette.text } else { palette.text_muted };
    let hovered = if active { palette.text } else { palette.text_soft };
    h_flex()
        .id(id)
        .group(id)
        .relative()
        .flex_none()
        .h(TAB_HEIGHT)
        .items_center()
        .justify_center()
        .gap(px(6.))
        .rounded(tokens::radius_lg())
        .cursor_pointer()
        .font_weight(FontWeight::MEDIUM)
        .text_color(resting)
        .map(|tab| if active { raised_tab_fill(tab.px(px(9.)), cx) } else { tab.w(ICON_TAB_WIDTH).hover(move |tab| tab.bg(palette.hover)) })
        .child(hover_icon(icon, resting, hovered, id.into()))
        .when(active, |tab| tab.child(label))
        .when(!active, |tab| tab.children(mark_dot(mark, cx)))
}

fn mark_dot(mark: TabMark, cx: &App) -> Option<Div> {
    let palette = theme::palette(cx);
    let color = match mark {
        TabMark::None => return None,
        TabMark::Has => palette.text_soft,
        TabMark::NeedsYou => palette.amber,
    };
    let ring = BoxShadow { color: palette.panel, offset: point(px(0.), px(0.)), blur_radius: px(0.), spread_radius: px(2.), inset: false };
    Some(div().absolute().top(px(5.)).right(px(6.)).size(px(6.)).rounded_full().bg(color).shadow(vec![ring]))
}
