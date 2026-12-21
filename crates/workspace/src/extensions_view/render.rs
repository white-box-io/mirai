//! The Extensions page: the selected extension's editor, like VS Code's extension tab, and a close button. The
//! list lives in the side bar (`SideView::Extensions`).

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex};
use gpui_kit::*;

use super::{CloseExtensions, ExtensionsView};

impl Render for ExtensionsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let close = div().absolute().top_1().right_2().child(
            Button::new("ext-close").ghost().xsmall().icon(ui::mirai_icon("close")).tooltip("Close Extensions").on_click(cx.listener(|_, _, _, cx| cx.emit(CloseExtensions))),
        );
        h_flex().id("extensions-page").relative().size_full().items_start().bg(theme.background).child(self.render_detail(cx)).child(close)
    }
}
