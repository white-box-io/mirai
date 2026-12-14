//! Mirai's logo mark: one path, drawn in the ink colour of the current theme.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;

const MARK_PATH: &str = "logo/mirai-mark.svg";
const MARK_WIDTH_OVER_HEIGHT: f32 = 1.0;
const INK_ON_LIGHT: u32 = 0x1c2933;
const INK_ON_DARK: u32 = 0xf5f5f5;

pub(crate) fn mirai_mark(height: Pixels, cx: &App) -> Svg {
    let ink = if cx.theme().mode.is_dark() { INK_ON_DARK } else { INK_ON_LIGHT };
    svg().path(MARK_PATH).text_color(rgb(ink)).w(height * MARK_WIDTH_OVER_HEIGHT).h(height).flex_none()
}
