//! The outer box and the bottom control row.

use super::GAP;
use gpui_kit::component::theme::Theme;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;

pub const BOX_PADDING: Pixels = px(12.);
const COMPACT_BELOW: u32 = 520;
static CONTROL_ROW_WIDTH: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// The outer box, like Synara's: token radius, hairline border (ring colour while focused), soft shadow.
pub fn composer_frame(_id: &'static str, focused: bool, _running: bool, theme: &Theme, children: Vec<AnyElement>) -> AnyElement {
    let dark = theme.mode.is_dark();
    let border = if focused { theme.ring } else { crate::synara::hairline(theme) };
    let surface = if dark { theme.popover } else { theme.background };
    v_flex()
        .relative()
        .w_full()
        .px(BOX_PADDING)
        .pt(BOX_PADDING)
        .pb(px(8.))
        .gap(GAP)
        .rounded(crate::synara::COMPOSER_RADIUS)
        .border_1()
        .border_color(border)
        .bg(surface)
        .shadow(soft_shadow(theme))
        .children(children)
        .into_any_element()
}

fn soft_shadow(theme: &Theme) -> Vec<BoxShadow> {
    let shadow = if theme.mode.is_dark() {
        BoxShadow { color: black().opacity(0.30), offset: point(px(0.), px(6.)), blur_radius: px(24.), spread_radius: px(-10.), inset: false }
    } else {
        BoxShadow { color: theme.foreground.opacity(0.07), offset: point(px(0.), px(4.)), blur_radius: px(18.), spread_radius: px(-6.), inset: false }
    };
    vec![shadow]
}

/// The bottom row of controls.
pub fn control_row() -> Div {
    h_flex().relative().w_full().min_w_0().h(px(28.)).gap(px(8.)).items_center().child(width_probe())
}

/// True once the control row has been measured narrower than `COMPACT_BELOW`.
pub fn is_compact() -> bool {
    let width = CONTROL_ROW_WIDTH.load(std::sync::atomic::Ordering::Relaxed);
    width > 0 && width < COMPACT_BELOW
}

/// Measures the control row and repaints when it crosses the compact width.
fn width_probe() -> impl IntoElement {
    canvas(
        |bounds, window, _| {
            let width = f32::from(bounds.size.width) as u32;
            let old = CONTROL_ROW_WIDTH.swap(width, std::sync::atomic::Ordering::Relaxed);
            if old == 0 || (old < COMPACT_BELOW) != (width < COMPACT_BELOW) {
                window.refresh();
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size_full()
}
