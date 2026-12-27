//! Sizes and colours the tour shares, taken from Synara's onboarding (`stage/stageTokens.ts`).

use gpui_kit::component::{ActiveTheme as _, v_flex};
use gpui_kit::*;

/// The column every screen shares (`max-w-[1200px]`).
pub(super) const COLUMN_MAX_WIDTH: f32 = 1200.;
/// Header height (`h-[44px]`).
pub(super) const HEADER_HEIGHT: f32 = 44.;
/// Side padding of every screen section (`px-8`).
pub(super) const SECTION_PADDING_X: f32 = 32.;

/// The "live" accent: connected agents, ready dots.
pub(super) fn live_color(cx: &App) -> Hsla {
    ::theme::palette(cx).accent
}

/// Hairlines and column guides (`border-foreground/8`).
pub(super) fn hairline(cx: &App) -> Hsla {
    cx.theme().foreground.opacity(0.08)
}

/// Floating faux-window card (`rounded-[14px] border bg-popover shadow`).
pub(super) fn stage_card(cx: &App) -> Div {
    v_flex().rounded(ui::kit::tokens::radius_2xl()).border_1().border_color(hairline(cx)).bg(cx.theme().popover).shadow(vec![
        BoxShadow { color: black().opacity(0.05), offset: point(px(0.), px(1.)), blur_radius: px(2.), spread_radius: px(0.), inset: false },
        BoxShadow { color: black().opacity(0.35), offset: point(px(0.), px(24.)), blur_radius: px(48.), spread_radius: px(-20.), inset: false },
    ])
}

/// Window width at which Synara's `sm` breakpoint starts.
pub(super) const BREAKPOINT_SM: f32 = 640.;
/// Window width at which Synara's `xl` breakpoint starts.
pub(super) const BREAKPOINT_XL: f32 = 1280.;
