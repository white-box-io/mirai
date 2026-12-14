//! Every text box of the page: one `Field` each, created once, kept in step with the model.
//! Typing writes to the model; selecting or undoing writes the model back into the boxes.

use std::collections::HashMap;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;
use qr_studio::content::QrContent;
use qr_studio::document::{Layout, LayerKind};

use super::QrStudioView;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum Field {
    LinkUrl,
    WifiSsid,
    WifiPassword,
    ContactName,
    ContactPhone,
    ContactEmail,
    ContactOrganisation,
    ContactUrl,
    UpiAddress,
    UpiPayee,
    UpiAmount,
    WhatsappNumber,
    WhatsappMessage,
    EmailAddress,
    EmailSubject,
    EmailBody,
    PhoneNumber,
    PlainText,
    Rows,
    Columns,
    CustomWidth,
    CustomHeight,
    QrHex,
    QrHexSecond,
    QrBackgroundHex,
    PageHex,
    PageHexSecond,
    LayerText,
    TextSize,
    TextHex,
    ShapeFill,
    ShapeStroke,
    ShapeStrokeWidth,
    ShapeRadius,
    QrSize,
    ImageOpacity,
    DesignName,
}

const ALL: [(Field, &str); 37] = [
    (Field::LinkUrl, "https://example.com"),
    (Field::WifiSsid, "Network name"),
    (Field::WifiPassword, "Password"),
    (Field::ContactName, "Full name"),
    (Field::ContactPhone, "Phone"),
    (Field::ContactEmail, "Email"),
    (Field::ContactOrganisation, "Organisation"),
    (Field::ContactUrl, "Website"),
    (Field::UpiAddress, "UPI ID (name@bank)"),
    (Field::UpiPayee, "Payee name"),
    (Field::UpiAmount, "Amount (optional)"),
    (Field::WhatsappNumber, "Number with country code"),
    (Field::WhatsappMessage, "Message (optional)"),
    (Field::EmailAddress, "Email address"),
    (Field::EmailSubject, "Subject"),
    (Field::EmailBody, "Body"),
    (Field::PhoneNumber, "Phone number"),
    (Field::PlainText, "Any text"),
    (Field::Rows, "Rows"),
    (Field::Columns, "Columns"),
    (Field::CustomWidth, "Width"),
    (Field::CustomHeight, "Height"),
    (Field::QrHex, "#000000"),
    (Field::QrHexSecond, "#1D4ED8"),
    (Field::QrBackgroundHex, "#FFFFFF"),
    (Field::PageHex, "#FFFFFF"),
    (Field::PageHexSecond, "#E5E7EB"),
    (Field::LayerText, "Text"),
    (Field::TextSize, "pt"),
    (Field::TextHex, "#111111"),
    (Field::ShapeFill, "none"),
    (Field::ShapeStroke, "none"),
    (Field::ShapeStrokeWidth, "mm"),
    (Field::ShapeRadius, "mm"),
    (Field::QrSize, "mm"),
    (Field::ImageOpacity, "0-100"),
    (Field::DesignName, "Design name"),
];

pub(super) fn create_inputs(window: &mut Window, cx: &mut Context<QrStudioView>, subscriptions: &mut Vec<Subscription>) -> HashMap<Field, Entity<InputState>> {
    let mut fields = HashMap::new();
    for (field, placeholder) in ALL {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        subscriptions.push(cx.subscribe_in(&input, window, move |this, input, event: &InputEvent, window, cx| match event {
            InputEvent::Change => {
                let text = input.read(cx).value().to_string();
                this.apply_field(field, &text, cx);
            }
            InputEvent::PressEnter { .. } => window.focus(&this.focus, cx),
            _ => {}
        }));
        fields.insert(field, input);
    }
    fields
}

fn parse_number(text: &str) -> Option<f32> {
    text.trim().parse::<f32>().ok().filter(|value| value.is_finite())
}

fn valid_hex(text: &str) -> Option<String> {
    qr_studio::colour::parse_hex(text).map(|_| qr_studio::colour::safe_hex(text, "#000000"))
}

impl QrStudioView {
    /// The QR layer the content form edits: the selected one, else the first.
    pub(super) fn qr_target(&self) -> Option<u64> {
        let selected_qr = self.selected.and_then(|id| self.document.layer(id)).filter(|layer| matches!(layer.kind, LayerKind::Qr(_)));
        selected_qr.or_else(|| self.document.layers.iter().find(|layer| matches!(layer.kind, LayerKind::Qr(_)))).map(|layer| layer.id)
    }

    pub(super) fn field_value(&self, field: Field) -> String {
        let selected = self.selected.and_then(|id| self.document.layer(id));
        let qr = self.qr_target().and_then(|id| self.document.layer(id)).and_then(|layer| match &layer.kind {
            LayerKind::Qr(qr) => Some(qr),
            _ => None,
        });
        let hex_of = |text: &str| text.to_string();
        match field {
            Field::Rows => matches_sticker(&self.document, true),
            Field::Columns => matches_sticker(&self.document, false),
            Field::CustomWidth => self.document.page.unit.format(self.document.page.dimensions_mm().0),
            Field::CustomHeight => self.document.page.unit.format(self.document.page.dimensions_mm().1),
            Field::PageHex => hex_of(&self.document.background.colour),
            Field::PageHexSecond => self.document.background.gradient_to.clone().unwrap_or_default(),
            Field::QrHex => qr.map(|qr| qr.colour.clone()).unwrap_or_default(),
            Field::QrHexSecond => qr.and_then(|qr| qr.gradient_to.clone()).unwrap_or_default(),
            Field::QrBackgroundHex => qr.and_then(|qr| qr.background.clone()).unwrap_or_default(),
            Field::DesignName => self.design_name.clone(),
            Field::LayerText | Field::TextSize | Field::TextHex => selected.map(|layer| selected_text_value(layer, field)).unwrap_or_default(),
            Field::ShapeFill | Field::ShapeStroke | Field::ShapeStrokeWidth | Field::ShapeRadius | Field::ImageOpacity | Field::QrSize => selected.map(|layer| selected_other_value(layer, field)).unwrap_or_default(),
            _ => qr.map(|qr| content_value(&qr.content, field)).unwrap_or_default(),
        }
    }

    /// Writes the model into every box that differs. Edits that came from typing change nothing here.
    pub(super) fn sync_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for (field, input) in self.fields.clone() {
            let wanted = self.field_value(field);
            if input.read(cx).value().as_ref() != wanted {
                input.update(cx, |input, cx| input.set_value(wanted, window, cx));
            }
        }
    }

    pub(super) fn apply_field(&mut self, field: Field, text: &str, cx: &mut Context<Self>) {
        if self.field_value(field) == text {
            return;
        }
        match field {
            Field::Rows | Field::Columns => self.apply_grid(field, text, cx),
            Field::CustomWidth | Field::CustomHeight => self.apply_custom_size(field, text, cx),
            Field::PageHex | Field::PageHexSecond => self.apply_page_colour(field, text, cx),
            Field::QrHex | Field::QrHexSecond | Field::QrBackgroundHex => self.apply_qr_colour(field, text, cx),
            Field::DesignName => self.design_name = text.to_string(),
            Field::LayerText | Field::TextSize | Field::TextHex | Field::ShapeFill | Field::ShapeStroke | Field::ShapeStrokeWidth | Field::ShapeRadius | Field::ImageOpacity | Field::QrSize => self.apply_selected(field, text, cx),
            _ => self.apply_content(field, text, cx),
        }
    }

    fn apply_grid(&mut self, field: Field, text: &str, cx: &mut Context<Self>) {
        let Some(value) = parse_number(text).map(|value| value.round().clamp(1.0, 12.0) as u32) else { return };
        self.edit_field(field, cx, move |document| {
            if let Layout::Sticker { rows, columns } = &mut document.layout {
                if field == Field::Rows { *rows = value } else { *columns = value }
            }
        });
    }

    fn apply_custom_size(&mut self, field: Field, text: &str, cx: &mut Context<Self>) {
        let Some(value) = parse_number(text).filter(|value| *value > 0.0) else { return };
        self.edit_field(field, cx, move |document| {
            let (width_mm, height_mm) = document.page.dimensions_mm();
            let unit = document.page.unit;
            let (mut width, mut height) = (unit.from_mm(width_mm), unit.from_mm(height_mm));
            if field == Field::CustomWidth { width = value } else { height = value }
            document.page.set_custom_in_unit(width, height);
            document.page.orientation = qr_studio::page::Orientation::Portrait;
        });
    }

    fn apply_page_colour(&mut self, field: Field, text: &str, cx: &mut Context<Self>) {
        let Some(hex) = valid_hex(text) else { return };
        self.edit_field(field, cx, move |document| if field == Field::PageHex { document.background.colour = hex } else { document.background.gradient_to = Some(hex) });
    }

    fn apply_qr_colour(&mut self, field: Field, text: &str, cx: &mut Context<Self>) {
        let (Some(hex), Some(id)) = (valid_hex(text), self.qr_target()) else { return };
        self.edit_field(field, cx, move |document| {
            if let Some(LayerKind::Qr(qr)) = document.layer_mut(id).map(|layer| &mut layer.kind) {
                match field {
                    Field::QrHex => qr.colour = hex,
                    Field::QrHexSecond => qr.gradient_to = Some(hex),
                    _ => qr.background = Some(hex),
                }
            }
        });
    }

    fn apply_content(&mut self, field: Field, text: &str, cx: &mut Context<Self>) {
        let Some(id) = self.qr_target() else { return };
        let text = text.to_string();
        self.edit_field(field, cx, move |document| {
            if let Some(LayerKind::Qr(qr)) = document.layer_mut(id).map(|layer| &mut layer.kind) {
                set_content_value(&mut qr.content, field, &text);
            }
        });
    }

    fn apply_selected(&mut self, field: Field, text: &str, cx: &mut Context<Self>) {
        let Some(id) = self.selected else { return };
        let text = text.to_string();
        self.edit_field(field, cx, move |document| {
            if let Some(layer) = document.layer_mut(id) {
                set_selected_value(layer, field, &text);
            }
        });
    }
}

fn matches_sticker(document: &qr_studio::document::Document, rows: bool) -> String {
    match document.layout {
        Layout::Sticker { rows: row_count, columns } => (if rows { row_count } else { columns }).to_string(),
        _ => if rows { "4" } else { "2" }.to_string(),
    }
}

fn selected_text_value(layer: &qr_studio::document::Layer, field: Field) -> String {
    let LayerKind::Text(text) = &layer.kind else { return String::new() };
    match field {
        Field::LayerText => text.text.clone(),
        Field::TextSize => format!("{}", text.size_pt),
        _ => text.colour.clone(),
    }
}

fn selected_other_value(layer: &qr_studio::document::Layer, field: Field) -> String {
    match (&layer.kind, field) {
        (LayerKind::Shape(shape), Field::ShapeFill) => shape.fill.clone(),
        (LayerKind::Shape(shape), Field::ShapeStroke) => shape.stroke.clone(),
        (LayerKind::Shape(shape), Field::ShapeStrokeWidth) => format!("{}", shape.stroke_width_mm),
        (LayerKind::Shape(shape), Field::ShapeRadius) => format!("{}", shape.corner_radius_mm),
        (LayerKind::Image(picture), Field::ImageOpacity) => format!("{}", (picture.opacity * 100.0).round()),
        (LayerKind::Qr(_), Field::QrSize) => format!("{}", layer.frame.width.round()),
        _ => String::new(),
    }
}

fn set_selected_value(layer: &mut qr_studio::document::Layer, field: Field, text: &str) {
    let number = parse_number(text);
    match (&mut layer.kind, field) {
        (LayerKind::Text(layer_text), Field::LayerText) => layer_text.text = text.to_string(),
        (LayerKind::Text(layer_text), Field::TextSize) => {
            if let Some(size) = number.filter(|size| *size > 0.0) {
                layer_text.size_pt = size.min(400.0);
            }
        }
        (LayerKind::Text(layer_text), Field::TextHex) => {
            if let Some(hex) = valid_hex(text) {
                layer_text.colour = hex;
            }
        }
        (LayerKind::Shape(shape), Field::ShapeFill) => {
            if text.trim().is_empty() {
                shape.fill.clear();
            } else if let Some(hex) = valid_hex(text) {
                shape.fill = hex;
            }
        }
        (LayerKind::Shape(shape), Field::ShapeStroke) => {
            if text.trim().is_empty() {
                shape.stroke.clear();
            } else if let Some(hex) = valid_hex(text) {
                shape.stroke = hex;
            }
        }
        (LayerKind::Shape(shape), Field::ShapeStrokeWidth) => {
            if let Some(width) = number {
                shape.stroke_width_mm = width.clamp(0.0, 20.0);
            }
        }
        (LayerKind::Shape(shape), Field::ShapeRadius) => {
            if let Some(radius) = number {
                shape.corner_radius_mm = radius.clamp(0.0, 100.0);
            }
        }
        (LayerKind::Image(picture), Field::ImageOpacity) => {
            if let Some(percent) = number {
                picture.opacity = (percent / 100.0).clamp(0.0, 1.0);
            }
        }
        (LayerKind::Qr(_), Field::QrSize) => {
            if let Some(side) = number.filter(|side| *side >= 5.0) {
                layer.frame.width = side.min(1000.0);
                layer.frame.height = side.min(1000.0);
            }
        }
        _ => {}
    }
}

fn content_value(content: &QrContent, field: Field) -> String {
    match (content, field) {
        (QrContent::Link { url }, Field::LinkUrl) => url.clone(),
        (QrContent::Wifi { ssid, .. }, Field::WifiSsid) => ssid.clone(),
        (QrContent::Wifi { password, .. }, Field::WifiPassword) => password.clone(),
        (QrContent::Contact { name, .. }, Field::ContactName) => name.clone(),
        (QrContent::Contact { phone, .. }, Field::ContactPhone) => phone.clone(),
        (QrContent::Contact { email, .. }, Field::ContactEmail) => email.clone(),
        (QrContent::Contact { organisation, .. }, Field::ContactOrganisation) => organisation.clone(),
        (QrContent::Contact { url, .. }, Field::ContactUrl) => url.clone(),
        (QrContent::Upi { address, .. }, Field::UpiAddress) => address.clone(),
        (QrContent::Upi { payee, .. }, Field::UpiPayee) => payee.clone(),
        (QrContent::Upi { amount, .. }, Field::UpiAmount) => amount.clone(),
        (QrContent::Whatsapp { number, .. }, Field::WhatsappNumber) => number.clone(),
        (QrContent::Whatsapp { message, .. }, Field::WhatsappMessage) => message.clone(),
        (QrContent::Email { address, .. }, Field::EmailAddress) => address.clone(),
        (QrContent::Email { subject, .. }, Field::EmailSubject) => subject.clone(),
        (QrContent::Email { body, .. }, Field::EmailBody) => body.clone(),
        (QrContent::Phone { number }, Field::PhoneNumber) => number.clone(),
        (QrContent::Text { text }, Field::PlainText) => text.clone(),
        _ => String::new(),
    }
}

fn set_content_value(content: &mut QrContent, field: Field, text: &str) {
    let value = text.to_string();
    match (content, field) {
        (QrContent::Link { url }, Field::LinkUrl) => *url = value,
        (QrContent::Wifi { ssid, .. }, Field::WifiSsid) => *ssid = value,
        (QrContent::Wifi { password, .. }, Field::WifiPassword) => *password = value,
        (QrContent::Contact { name, .. }, Field::ContactName) => *name = value,
        (QrContent::Contact { phone, .. }, Field::ContactPhone) => *phone = value,
        (QrContent::Contact { email, .. }, Field::ContactEmail) => *email = value,
        (QrContent::Contact { organisation, .. }, Field::ContactOrganisation) => *organisation = value,
        (QrContent::Contact { url, .. }, Field::ContactUrl) => *url = value,
        (QrContent::Upi { address, .. }, Field::UpiAddress) => *address = value,
        (QrContent::Upi { payee, .. }, Field::UpiPayee) => *payee = value,
        (QrContent::Upi { amount, .. }, Field::UpiAmount) => *amount = value,
        (QrContent::Whatsapp { number, .. }, Field::WhatsappNumber) => *number = value,
        (QrContent::Whatsapp { message, .. }, Field::WhatsappMessage) => *message = value,
        (QrContent::Email { address, .. }, Field::EmailAddress) => *address = value,
        (QrContent::Email { subject, .. }, Field::EmailSubject) => *subject = value,
        (QrContent::Email { body, .. }, Field::EmailBody) => *body = value,
        (QrContent::Phone { number }, Field::PhoneNumber) => *number = value,
        (QrContent::Text { text }, Field::PlainText) => *text = value,
        _ => {}
    }
}
