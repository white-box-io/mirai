//! The Extensions page: the selected extension's editor, like VS Code's extension tab, and a close button. The
//! list lives in the side bar (`SideView::Extensions`).

use gpui_kit::component::h_flex;
use gpui_kit::*;
use ui::kit::shell::icon_button::small_icon_button;

use super::{CloseExtensions, ExtensionsView};

impl Render for ExtensionsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let close = div().absolute().top_1().right_2().child(small_icon_button("ext-close", "close", cx).tooltip("Close Extensions").on_click(cx.listener(|_, _, _, cx| cx.emit(CloseExtensions))));
        h_flex().id("extensions-page").relative().size_full().items_start().bg(::theme::palette(cx).panel).child(self.render_detail(cx)).child(close)
    }
}
