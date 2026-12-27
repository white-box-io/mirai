//! The search pill in the middle of the window; it opens the command palette.

use gpui_kit::component::kbd::Kbd;
use gpui_kit::*;
use ui::kit::shell::title_bar::search_pill;

use crate::MiraiWindow;
use crate::keymap::{KEY_CONTEXT, OpenCommandPalette};

/// Half of the shared search pill's 240 px.
const SEARCH_HALF_WIDTH: Pixels = px(120.);
/// The row's 6 px left padding and the 8 px gap before the pill.
const BEFORE_PILL: Pixels = px(14.);
const MIN_WINDOW_WIDTH: Pixels = px(1010.);
const MIN_WINDOW_WIDTH_RECORDING: Pixels = px(1170.);

pub(super) fn search_fits(window_width: Pixels, recording: bool) -> bool {
    window_width >= if recording { MIN_WINDOW_WIDTH_RECORDING } else { MIN_WINDOW_WIDTH }
}

/// The width of everything left of the pill that puts the pill in the window's middle.
pub(super) fn left_space(window_width: Pixels) -> Pixels {
    window_width / 2. - SEARCH_HALF_WIDTH - BEFORE_PILL
}

fn palette_shortcut(window: &Window) -> SharedString {
    let binding = KeyContext::parse(KEY_CONTEXT).ok().and_then(|context| window.highest_precedence_binding_for_action_in_context(&OpenCommandPalette, context));
    let keys = binding.and_then(|binding| binding.keystrokes().first().map(|key| Kbd::format(key.as_keystroke())));
    keys.map(|keys| keys.replace('+', " ")).unwrap_or_default().into()
}

impl MiraiWindow {
    pub(super) fn render_title_search(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        search_pill("title-search", palette_shortcut(window), cx)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|this, _, window, cx| this.on_open_command_palette(&OpenCommandPalette, window, cx)))
    }
}
