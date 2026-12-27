//! The corner size chosen in Settings → Appearance, for Mirai's own pieces and for gpui-kit's components alike.

use gpui_kit::component::theme::Theme;
use gpui_kit::{App, Pixels, px};
use std::sync::atomic::{AtomicU32, Ordering};

/// The base the design is drawn at ("Round").
const DESIGN_BASE: f32 = 8.;
/// gpui-kit's controls (buttons, fields) and its large surfaces (dialogs, notifications), at the design base.
const CONTROL_RADIUS: f32 = 7.;
const SURFACE_RADIUS: f32 = 12.;

static CORNER_BASE_BITS: AtomicU32 = AtomicU32::new(DESIGN_BASE.to_bits());

pub fn corner_base() -> f32 {
    f32::from_bits(CORNER_BASE_BITS.load(Ordering::Relaxed))
}

/// `design_px` scaled to the chosen corners: the design's own number at Round, 0 at Sharp.
pub fn corner_radius(design_px: f32) -> Pixels {
    px(scaled(corner_base(), design_px))
}

fn scaled(base: f32, design_px: f32) -> f32 {
    design_px * base / DESIGN_BASE
}

pub fn set_corner_base(base_px: f32, cx: &mut App) {
    CORNER_BASE_BITS.store(base_px.max(0.).to_bits(), Ordering::Relaxed);
    apply(Theme::global_mut(cx));
    Theme::sync_base(cx);
    cx.refresh_windows();
}

pub(crate) fn apply(theme: &mut Theme) {
    theme.radius = corner_radius(CONTROL_RADIUS);
    theme.radius_lg = corner_radius(SURFACE_RADIUS);
}

#[cfg(test)]
mod tests {
    use super::scaled;

    #[::core::prelude::v1::test]
    fn round_is_the_design_and_sharp_is_square() {
        assert_eq!(scaled(8., 12.), 12.);
        assert_eq!(scaled(4., 12.), 6.);
        assert_eq!(scaled(0., 12.), 0.);
    }
}
