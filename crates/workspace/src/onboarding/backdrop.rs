//! The character-built landscape behind the tour and the soft fade that keeps the hero copy legible.
//! The four SVG layers of Synara's backdrop are pre-composited into one picture per theme
//! (top fade mask and dark opacity baked in); it fades in over 700 ms and then stays still.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;
use std::sync::Arc;
use std::time::Duration;

const PICTURE_MIN_WIDTH: f32 = 1600.;
const FADE_IN: Duration = Duration::from_millis(700);
const COPY_FADE_HEIGHT: f32 = 400.;
/// `via-65%` of the copy fade.
const COPY_FADE_MIDDLE: f32 = COPY_FADE_HEIGHT * 0.65;

/// The landscape, anchored to the bottom centre: `w-[max(100%,1600px)]`, 16:9.
pub(super) fn landscape(picture: Arc<Image>, dark: bool, window: &Window) -> AnyElement {
    let viewport_width = f32::from(window.viewport_size().width);
    let width = viewport_width.max(PICTURE_MIN_WIDTH);
    let height = width * 9. / 16.;
    div()
        .absolute()
        .bottom_0()
        .left(px((viewport_width - width) / 2.))
        .w(px(width))
        .h(px(height))
        .child(img(picture).w(px(width)).h(px(height)).object_fit(ObjectFit::Fill))
        .with_animation(
            ElementId::Name(format!("onboarding-landscape-{dark}").into()),
            Animation::new(FADE_IN).with_easing(ease_out_quint()),
            |picture, progress| picture.opacity(progress),
        )
        .into_any_element()
}

/// `h-[400px]` from background/90 through background/80 at 65% to transparent.
pub(super) fn copy_fade(cx: &App) -> AnyElement {
    let background = cx.theme().background;
    let upper = linear_gradient(180., linear_color_stop(background.opacity(0.9), 0.), linear_color_stop(background.opacity(0.8), 1.));
    let lower = linear_gradient(180., linear_color_stop(background.opacity(0.8), 0.), linear_color_stop(background.opacity(0.), 1.));
    div()
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .h(px(COPY_FADE_HEIGHT))
        .child(div().absolute().top_0().left_0().right_0().h(px(COPY_FADE_MIDDLE)).bg(upper))
        .child(div().absolute().top(px(COPY_FADE_MIDDLE)).left_0().right_0().h(px(COPY_FADE_HEIGHT - COPY_FADE_MIDDLE)).bg(lower))
        .into_any_element()
}
