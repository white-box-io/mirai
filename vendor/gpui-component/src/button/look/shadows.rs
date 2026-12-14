//! The shadow pieces every Mirai button look is built from.

use gpui::{BoxShadow, Hsla, point, px};

pub(super) fn top_highlight(strength: f32) -> BoxShadow {
    BoxShadow { color: gpui::white().opacity(strength), offset: point(px(0.), px(0.8)), blur_radius: px(0.), spread_radius: px(-0.25), inset: true }
}

pub(super) fn soft_glow(color: Hsla, strength: f32) -> BoxShadow {
    BoxShadow { color: color.opacity(strength), offset: point(px(0.), px(0.5)), blur_radius: px(1.5), spread_radius: px(0.), inset: false }
}

pub(super) fn focus_ring(color: Hsla) -> BoxShadow {
    BoxShadow { color: color.opacity(0.5), offset: point(px(0.), px(0.)), blur_radius: px(0.), spread_radius: px(3.5), inset: false }
}
