//! Module shape: square, rounded or dots.

use gpui_kit::*;
use qr_studio::document::{LayerKind, QrStyle};

use super::widgets::{chip, chip_row, section};
use crate::qr_page::QrStudioView;

impl QrStudioView {
    pub(super) fn render_style_section(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let current = self.qr_target().and_then(|id| self.document.layer(id)).and_then(|layer| match &layer.kind {
            LayerKind::Qr(qr) => Some(qr.style),
            _ => None,
        });
        let Some(current) = current else { return div().into_any_element() };
        let mut chips = chip_row();
        for style in QrStyle::ALL {
            chips = chips.child(chip(format!("qr-style-{}", style.label()), style.label(), current == style).on_click(cx.listener(move |this, _, _, cx| {
                let Some(id) = this.qr_target() else { return };
                this.edit(cx, move |document| {
                    if let Some(LayerKind::Qr(qr)) = document.layer_mut(id).map(|layer| &mut layer.kind) {
                        qr.style = style;
                    }
                });
            })));
        }
        section("QR style", cx).child(chips).into_any_element()
    }
}
