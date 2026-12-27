//! Mirai's logo mark: one path, in the quiet gray of the top bar.

use gpui_kit::*;

const MARK_PATH: &str = "logo/mirai-mark.svg";
const MARK_WIDTH_OVER_HEIGHT: f32 = 1.0;

pub(crate) fn mirai_mark(height: Pixels, cx: &App) -> Svg {
    svg().path(MARK_PATH).text_color(theme::palette(cx).text_soft).w(height * MARK_WIDTH_OVER_HEIGHT).h(height).flex_none()
}
