//! Synara `Skeleton`: `animate-skeleton rounded-sm bg-muted` with a moving highlight
//! (`linear-gradient(120deg, transparent 40%, white/64% light | white/4% dark, transparent 60%)`, 2 s linear loop).
//! Here the highlight is a soft opacity pulse on the muted fill, on the same 2 s cycle.

use super::tokens::*;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;
const CYCLE_MS: u64 = 2000;

pub fn skeleton(id: impl Into<SharedString>, width: Pixels, height: Pixels, cx: &App) -> AnyElement {
    let bar = div()
        .w(width)
        .h(height)
        .flex_none()
        .rounded(radius_sm())
        .bg(cx.theme().foreground.opacity(0.08));
    crate::animation_gate::animate_while_active(bar, ElementId::Name(id.into()), CYCLE_MS, |bar, delta| bar.opacity(0.6 + 0.4 * (1. - (delta * std::f32::consts::TAU).cos()) / 2.))
}
