//! The round send button: an ink gradient, a light rim, an inner highlight and small white sparkles
//! ("glitter"). Dimmed while the draft is empty.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

const SIZE: Pixels = px(32.);
/// (left, top, size, opacity) of each four-point sparkle, in px inside the button.
const SPARKLES: [(f32, f32, f32, f32); 7] =
    [(6., 7., 4., 0.85), (22., 5., 3., 0.6), (24., 20., 5., 0.9), (8., 22., 2., 0.5), (15., 3., 2., 0.45), (27., 13., 2., 0.7), (4., 15., 3., 0.55)];

fn sparkle(left: f32, top: f32, size: f32, opacity: f32, color: Hsla) -> Div {
    div().absolute().left(px(left)).top(px(top - size)).text_size(px(size * 2.)).line_height(px(size * 2.)).text_color(color.opacity(opacity)).child("✦")
}

/// The ink colours for the gradient: a lighter top, the ink itself at the bottom.
fn gradient_stops(ink: Hsla) -> (Hsla, Hsla) {
    let lifted = Hsla { l: (ink.l + if ink.l < 0.5 { 0.24 } else { -0.18 }).clamp(0., 1.), ..ink };
    (lifted, ink)
}

pub(super) fn send_button(enabled: bool, cx: &App) -> Stateful<Div> {
    let theme = cx.theme();
    let (top, bottom) = gradient_stops(theme.foreground);
    let glyph = theme.background;
    let rim = if theme.mode.is_dark() { black().opacity(0.25) } else { white().opacity(0.18) };
    let sparkles = SPARKLES.iter().map(move |(left, top, size, opacity)| sparkle(*left, *top, *size, *opacity, glyph));
    div()
        .id("mmwm-send")
        .relative()
        .size(SIZE)
        .flex_none()
        .rounded_full()
        .overflow_hidden()
        .border_1()
        .border_color(rim)
        .bg(linear_gradient(180., linear_color_stop(top, 0.), linear_color_stop(bottom, 1.)))
        .shadow(vec![
            BoxShadow { color: theme.foreground.opacity(0.35), offset: point(px(0.), px(2.)), blur_radius: px(8.), spread_radius: px(0.), inset: false },
            BoxShadow { color: glyph.opacity(0.25), offset: point(px(0.), px(1.)), blur_radius: px(0.), spread_radius: px(0.), inset: true },
        ])
        .opacity(if enabled { 1. } else { 0.55 })
        .when(enabled, |button| button.cursor_pointer())
        .children(sparkles)
        .child(div().absolute().inset_0().flex().items_center().justify_center().child(ui::mirai_icon("arrow-up").size(px(15.)).text_color(glyph)))
}
