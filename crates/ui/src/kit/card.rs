//! Card and inset surfaces. Synara has no `card.tsx`; these mirror its raised surfaces:
//! `RAISED_SURFACE_CHROME_CLASS_NAME` = `border border-[--surface-border] COMPOSER_SURFACE_SHADOW dark:border-0`
//! (cards, `rounded-xl`), and the inset block that holds the panels (`--app-rail-inset-radius` = 1.3 * radius = 13 px,
//! 1 px hairline black 10% light / white 9% dark).

use super::tokens::*;
use gpui_kit::component::{ActiveTheme as _, v_flex};
use gpui_kit::*;

pub const INSET_RADIUS: Pixels = px(0.);

pub fn card_surface(cx: &App) -> Div {
    let card = v_flex().bg(surface(cx)).text_color(cx.theme().popover_foreground).rounded(radius_xl()).shadow(composer_surface_shadow(cx));
    if is_dark(cx) { card } else { card.border_1().border_color(hairline(cx)) }
}

pub fn inset_surface(cx: &App) -> Div {
    v_flex().bg(background(cx)).rounded(INSET_RADIUS).border_1().border_color(hairline(cx)).overflow_hidden()
}

fn hairline(cx: &App) -> Hsla {
    if is_dark(cx) { white().opacity(0.09) } else { black().opacity(0.10) }
}
