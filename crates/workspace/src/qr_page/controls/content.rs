//! What the QR says: type chips, the form for that type, then the scan check line.

use gpui_kit::component::button::Button;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;
use qr_studio::content::{ContentKind, QrContent, WifiSecurity};
use qr_studio::document::LayerKind;

use super::widgets::{chip, chip_row, section};
use crate::qr_page::QrStudioView;
use crate::qr_page::fields::Field;

impl QrStudioView {
    pub(super) fn render_content_section(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let content = self.qr_target().and_then(|id| self.document.layer(id)).and_then(|layer| match &layer.kind {
            LayerKind::Qr(qr) => Some(qr.content.clone()),
            _ => None,
        });
        let current_kind = content.as_ref().map(QrContent::kind);
        let mut chips = chip_row();
        for kind in ContentKind::ALL {
            chips = chips.child(chip(format!("qr-kind-{}", kind.label()), kind.label(), current_kind == Some(kind)).on_click(cx.listener(move |this, _, window, cx| this.set_content_kind(kind, window, cx))));
        }
        let form = match content {
            Some(content) => v_flex().gap_2().child(self.content_form(&content, cx)).child(self.render_scan_line(cx)).into_any_element(),
            None => Button::new("qr-add-first").outline().label("Add a QR code").on_click(cx.listener(|this, _, window, cx| this.add_qr(window, cx))).into_any_element(),
        };
        section("QR content", cx).child(chips).child(form)
    }

    fn content_form(&self, content: &QrContent, cx: &mut Context<Self>) -> Div {
        let column = v_flex().gap_2();
        match content {
            QrContent::Link { .. } => column.child(self.labelled_input("Link", Field::LinkUrl, cx)),
            QrContent::Wifi { security, hidden, .. } => column
                .child(self.labelled_input("Network", Field::WifiSsid, cx))
                .child(self.labelled_input("Password", Field::WifiPassword, cx))
                .child(self.wifi_security_row(*security, cx))
                .child(self.wifi_hidden_row(*hidden, cx)),
            QrContent::Contact { .. } => column
                .child(self.labelled_input("Name", Field::ContactName, cx))
                .child(self.labelled_input("Phone", Field::ContactPhone, cx))
                .child(self.labelled_input("Email", Field::ContactEmail, cx))
                .child(self.labelled_input("Company", Field::ContactOrganisation, cx))
                .child(self.labelled_input("Website", Field::ContactUrl, cx)),
            QrContent::Upi { .. } => column.child(self.labelled_input("UPI ID", Field::UpiAddress, cx)).child(self.labelled_input("Payee", Field::UpiPayee, cx)).child(self.labelled_input("Amount", Field::UpiAmount, cx)),
            QrContent::Whatsapp { .. } => column.child(self.labelled_input("Number", Field::WhatsappNumber, cx)).child(self.labelled_input("Message", Field::WhatsappMessage, cx)),
            QrContent::Email { .. } => column.child(self.labelled_input("To", Field::EmailAddress, cx)).child(self.labelled_input("Subject", Field::EmailSubject, cx)).child(self.labelled_input("Body", Field::EmailBody, cx)),
            QrContent::Phone { .. } => column.child(self.labelled_input("Number", Field::PhoneNumber, cx)),
            QrContent::Text { .. } => column.child(self.labelled_input("Text", Field::PlainText, cx)),
        }
    }

    fn wifi_security_row(&self, current: WifiSecurity, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let mut row = h_flex().gap_1();
        for security in WifiSecurity::ALL {
            row = row.child(chip(format!("qr-wifi-{}", security.label()), security.label(), current == security).on_click(cx.listener(move |this, _, _, cx| this.set_wifi(cx, move |ssid_security, _| *ssid_security = security))));
        }
        row
    }

    fn wifi_hidden_row(&self, hidden: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        Checkbox::new("qr-wifi-hidden").label("Hidden network").checked(hidden).on_click(cx.listener(|this, _, _, cx| this.set_wifi(cx, |_, hidden| *hidden = !*hidden)))
    }

    fn set_wifi(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut WifiSecurity, &mut bool)) {
        let Some(id) = self.qr_target() else { return };
        self.edit(cx, move |document| {
            if let Some(LayerKind::Qr(qr)) = document.layer_mut(id).map(|layer| &mut layer.kind) {
                if let QrContent::Wifi { security, hidden, .. } = &mut qr.content {
                    change(security, hidden);
                }
            }
        });
    }
}
