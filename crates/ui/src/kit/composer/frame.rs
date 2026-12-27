//! The message box (`.bezel`, `.composer`, `.ctx` in the v2 frames): a blue frame that holds the input and, under it,
//! the row with the folder, the branch and what changed.

use crate::kit::tokens;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;

/// The box's side padding; rows inside line up with it.
pub const BOX_PADDING: Pixels = px(14.);
const BEZEL: Pixels = px(4.);
const COMPACT_BELOW: u32 = 360;
static CONTROL_ROW_WIDTH: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// The whole box: `children` inside the input's surface, `context` on the blue frame under it.
pub fn composer_frame(focused: bool, children: Vec<AnyElement>, context: Option<AnyElement>, cx: &App) -> AnyElement {
    div()
        .relative()
        .w_full()
        .rounded(tokens::radius_3xl())
        .children(bezel_layers(cx))
        .child(v_flex().relative().w_full().p(BEZEL).child(input_surface(focused, children, cx)).children(context))
        .into_any_element()
}

/// The frame's colour. GPUI has no radial gradients, so the design's two corner glows are diagonal ones that fade out.
fn bezel_layers(cx: &App) -> [Div; 3] {
    let palette = theme::palette(cx);
    let layer = |fill: Background| div().absolute().inset_0().rounded(tokens::radius_3xl()).bg(fill);
    let glow = |angle: f32, color: Hsla| linear_gradient(angle, linear_color_stop(color, 0.), linear_color_stop(color.opacity(0.), 0.6));
    [
        layer(linear_gradient(120., linear_color_stop(palette.bezel_from, 0.), linear_color_stop(palette.bezel_to, 1.))),
        layer(glow(45., palette.bezel_glow_start)),
        layer(glow(225., palette.bezel_glow_end)),
    ]
}

fn input_surface(focused: bool, children: Vec<AnyElement>, cx: &App) -> Div {
    let palette = theme::palette(cx);
    let edge = if focused { palette.accent.opacity(0.55) } else { palette.composer_edge };
    v_flex()
        .relative()
        .w_full()
        .pt(px(12.))
        .pr(px(8.))
        .pb(px(8.))
        .pl(BOX_PADDING)
        .gap(px(14.))
        .rounded(tokens::radius_2xl())
        .bg(linear_gradient(180., linear_color_stop(palette.composer_top, 0.), linear_color_stop(palette.composer_bottom, 0.7)))
        .shadow(vec![
            shadow_layer(palette.composer_shadow, 4., 7., 0., false),
            shadow_layer(edge, 0., 0., 1., true),
            shadow_layer(palette.composer_shine, 1., 0., 0., true),
        ])
        .children(children)
}

fn shadow_layer(color: Hsla, offset_y: f32, sigma: f32, spread: f32, inset: bool) -> BoxShadow {
    BoxShadow { color, offset: point(px(0.), px(offset_y)), blur_radius: px(sigma), spread_radius: px(spread), inset }
}

/// The row under the input: `context_chip`s, a `div().flex_1()`, then `context_note`.
pub fn context_row() -> Div {
    h_flex().w_full().min_w_0().h(px(30.)).mt(px(2.)).pl(px(2.)).pr(px(4.)).gap(px(2.)).items_center()
}

/// The bottom row of controls, 32 px tall for the send button.
pub fn control_row() -> Div {
    h_flex().relative().w_full().min_w_0().h(super::SEND_SIZE).ml(px(-6.)).gap(px(2.)).items_center().child(width_probe())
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
