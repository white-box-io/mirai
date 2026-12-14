//! The left column: title, then one section per job, top to bottom.

mod add;
mod background;
mod batch;
mod colour;
mod content;
mod layers;
mod page;
mod qr_style;
mod scan;
mod selected;
mod widgets;

use gpui_kit::component::{ActiveTheme as _, v_flex};
use gpui_kit::*;

use super::{PANEL_WIDTH, QrStudioView};

impl QrStudioView {
    pub(super) fn render_controls(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        v_flex()
            .flex_none()
            .w(px(PANEL_WIDTH))
            .h_full()
            .border_r_1()
            .border_color(theme.border)
            .child(div().flex_none().h(px(44.)).px_3().flex().items_center().border_b_1().border_color(theme.border).text_sm().font_weight(FontWeight::MEDIUM).child("QR Studio"))
            .child(
                div().id("qr-controls-scroll").flex_1().min_h_0().overflow_y_scroll().child(
                    v_flex()
                        .child(self.render_content_section(cx))
                        .child(self.render_layout_section(cx))
                        .child(self.render_page_section(cx))
                        .child(self.render_colour_section(cx))
                        .child(self.render_style_section(cx))
                        .child(self.render_add_section(cx))
                        .child(self.render_background_section(cx))
                        .children(self.render_selected_section(cx))
                        .child(self.render_batch_section(cx))
                        .child(self.render_layers_section(cx)),
                ),
            )
    }
}
