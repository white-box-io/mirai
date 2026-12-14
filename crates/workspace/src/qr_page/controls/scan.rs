//! The line under the QR content: "Scans correctly" or what to fix.

use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex};
use gpui_kit::*;
use qr_studio::document::LayerKind;
use qr_studio::scan_check::check;

use crate::qr_page::QrStudioView;

impl QrStudioView {
    pub(super) fn render_scan_line(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let Some(layer) = self.qr_target().and_then(|id| self.document.layer(id)) else { return div().into_any_element() };
        let LayerKind::Qr(qr) = &layer.kind else { return div().into_any_element() };
        let result = check(qr, &self.document.background.colour);
        let (icon, colour) = if result.ok { ("check-circle", theme.success) } else { ("warning", theme.warning) };
        h_flex()
            .gap_2()
            .items_start()
            .child(div().flex_none().pt_0p5().text_color(colour).child(ui::mirai_icon(icon).small()))
            .child(div().flex_1().min_w_0().text_xs().text_color(colour).child(result.message))
            .into_any_element()
    }
}
