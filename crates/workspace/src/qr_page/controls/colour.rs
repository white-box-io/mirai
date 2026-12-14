//! QR colour (solid or gradient) and the colour behind the code.

use gpui_kit::component::v_flex;
use gpui_kit::*;
use qr_studio::document::LayerKind;

use super::widgets::{SWATCHES, PAGE_SWATCHES, chip, chip_row, section, small_label};
use crate::qr_page::QrStudioView;
use crate::qr_page::fields::Field;

impl QrStudioView {
    fn qr_state(&self) -> Option<(bool, Option<String>)> {
        let layer = self.qr_target().and_then(|id| self.document.layer(id))?;
        match &layer.kind {
            LayerKind::Qr(qr) => Some((qr.gradient_to.is_some(), qr.background.clone())),
            _ => None,
        }
    }

    pub(super) fn render_colour_section(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let Some((gradient, background)) = self.qr_state() else { return div().into_any_element() };
        let gradient_chip = chip("qr-gradient", "Gradient", gradient).on_click(cx.listener(move |this, _, window, cx| this.set_qr_gradient(!gradient, window, cx)));
        let backgrounds = chip_row()
            .child(chip("qr-bg-white", "White", background.as_deref().is_some_and(|hex| hex.eq_ignore_ascii_case("#FFFFFF"))).on_click(cx.listener(|this, _, window, cx| this.set_qr_background(Some("#FFFFFF"), window, cx))))
            .child(chip("qr-bg-clear", "Transparent", background.is_none()).on_click(cx.listener(|this, _, window, cx| this.set_qr_background(None, window, cx))));
        let mut column = v_flex().gap_2().child(small_label("QR colour", cx)).child(self.colour_row("qr-colour", Field::QrHex, SWATCHES, cx)).child(chip_row().child(gradient_chip));
        if gradient {
            column = column.child(self.colour_row("qr-colour-2", Field::QrHexSecond, SWATCHES, cx));
        }
        column = column.child(small_label("Behind the code", cx)).child(backgrounds);
        if background.is_some() {
            column = column.child(self.colour_row("qr-bg", Field::QrBackgroundHex, PAGE_SWATCHES, cx));
        }
        section("QR colour", cx).child(column).into_any_element()
    }

    fn set_qr_gradient(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.qr_target() else { return };
        self.edit(cx, move |document| {
            if let Some(LayerKind::Qr(qr)) = document.layer_mut(id).map(|layer| &mut layer.kind) {
                qr.gradient_to = on.then(|| "#1D4ED8".to_string());
            }
        });
        self.sync_fields(window, cx);
    }

    fn set_qr_background(&mut self, colour: Option<&'static str>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.qr_target() else { return };
        self.edit(cx, move |document| {
            if let Some(LayerKind::Qr(qr)) = document.layer_mut(id).map(|layer| &mut layer.kind) {
                qr.background = colour.map(str::to_string);
            }
        });
        self.sync_fields(window, cx);
    }
}
