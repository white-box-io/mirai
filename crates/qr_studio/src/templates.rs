//! The six built-in templates.

use crate::content::{QrContent, WifiSecurity};
use crate::document::{Background, Document, Frame, FontWeight, Layout, LayerKind, QrLayer, QrStyle, TextAlign, TextLayer, default_qr_kind};
use crate::page::{Orientation, Page, PaperSize};

pub struct Template {
    pub id: &'static str,
    pub name: &'static str,
    pub document: Document,
}

fn text(content: &str, size_pt: f32, weight: FontWeight, align: TextAlign, colour: &str) -> LayerKind {
    LayerKind::Text(TextLayer { text: content.into(), family: "Segoe UI".into(), size_pt, weight, align, colour: colour.into() })
}

fn qr(content: QrContent) -> LayerKind {
    match default_qr_kind() {
        LayerKind::Qr(base) => LayerKind::Qr(QrLayer { content, ..base }),
        other => other,
    }
}

fn empty(page: Page, layout: Layout) -> Document {
    Document { page, layout, ..Document::default() }
}

fn event_poster() -> Document {
    let mut document = empty(Page::new(PaperSize::A4, Orientation::Portrait), Layout::Single);
    document.background = Background { colour: "#111827".into(), gradient_to: Some("#1F2937".into()), image: None };
    document.add_layer(text("Event name", 44.0, FontWeight::Bold, TextAlign::Center, "#FFFFFF"), Frame::new(15.0, 35.0, 180.0, 40.0));
    document.add_layer(text("Date · Venue · City", 16.0, FontWeight::Regular, TextAlign::Center, "#D1D5DB"), Frame::new(15.0, 90.0, 180.0, 12.0));
    document.add_layer(qr(QrContent::Link { url: "https://example.com/register".into() }), Frame::new(55.0, 120.0, 100.0, 100.0));
    document.add_layer(text("Scan to register", 20.0, FontWeight::Medium, TextAlign::Center, "#FFFFFF"), Frame::new(15.0, 235.0, 180.0, 12.0));
    document
}

fn table_tent() -> Document {
    let mut document = empty(Page::new(PaperSize::A5, Orientation::Landscape), Layout::TableTent);
    document.add_layer(text("Scan to order", 28.0, FontWeight::Bold, TextAlign::Left, "#111111"), Frame::new(14.0, 18.0, 115.0, 20.0));
    document.add_layer(text("Menu, offers and payment", 14.0, FontWeight::Regular, TextAlign::Left, "#4B5563"), Frame::new(14.0, 42.0, 115.0, 10.0));
    document.add_layer(qr(QrContent::Link { url: "https://example.com/menu".into() }), Frame::new(140.0, 10.0, 54.0, 54.0));
    document
}

fn wifi_card() -> Document {
    let mut document = empty(Page::new(PaperSize::A6, Orientation::Portrait), Layout::Single);
    document.add_layer(text("Join our Wi-Fi", 24.0, FontWeight::Bold, TextAlign::Center, "#111111"), Frame::new(8.0, 18.0, 89.0, 14.0));
    document.add_layer(qr(QrContent::Wifi { ssid: "NetworkName".into(), password: "password".into(), security: WifiSecurity::Wpa, hidden: false }), Frame::new(20.0, 45.0, 65.0, 65.0));
    document.add_layer(text("Point your camera at the code", 11.0, FontWeight::Regular, TextAlign::Center, "#4B5563"), Frame::new(8.0, 120.0, 89.0, 8.0));
    document
}

fn business_card() -> Document {
    let mut document = empty(Page::custom(85.0, 55.0), Layout::Single);
    document.add_layer(text("Your Name", 15.0, FontWeight::Bold, TextAlign::Left, "#111111"), Frame::new(6.0, 10.0, 46.0, 8.0));
    document.add_layer(text("Role · Company\nphone · email", 8.0, FontWeight::Regular, TextAlign::Left, "#4B5563"), Frame::new(6.0, 22.0, 46.0, 14.0));
    document.add_layer(qr(QrContent::Contact { name: "Your Name".into(), phone: "+91 90000 00000".into(), email: "you@example.com".into(), organisation: "Company".into(), url: String::new() }), Frame::new(55.0, 13.0, 25.0, 25.0));
    document
}

fn product_label() -> Document {
    let mut document = empty(Page::new(PaperSize::A6, Orientation::Portrait), Layout::Single);
    document.add_layer(text("Product name", 26.0, FontWeight::Bold, TextAlign::Left, "#111111"), Frame::new(10.0, 14.0, 85.0, 24.0));
    document.add_layer(text("Rs 499", 36.0, FontWeight::Bold, TextAlign::Left, "#0F766E"), Frame::new(10.0, 50.0, 85.0, 16.0));
    document.add_layer(qr(QrContent::Link { url: "https://example.com/product".into() }), Frame::new(22.5, 85.0, 60.0, 60.0));
    document
}

fn sticker_sheet() -> Document {
    let mut document = empty(Page::new(PaperSize::A4, Orientation::Portrait), Layout::Sticker { rows: 4, columns: 2 });
    document.add_layer(qr(QrContent::Link { url: "https://example.com".into() }), Frame::new(6.0, 10.0, 50.0, 50.0));
    document.add_layer(text("Scan me", 18.0, FontWeight::Bold, TextAlign::Left, "#111111"), Frame::new(60.0, 24.0, 34.0, 10.0));
    let _ = QrStyle::Square;
    document
}

pub fn builtin() -> Vec<Template> {
    vec![
        Template { id: "event-poster", name: "Event poster", document: event_poster() },
        Template { id: "table-tent", name: "Table tent", document: table_tent() },
        Template { id: "wifi-card", name: "Wi-Fi card", document: wifi_card() },
        Template { id: "business-card", name: "Business card", document: business_card() },
        Template { id: "product-label", name: "Product label", document: product_label() },
        Template { id: "sticker-sheet", name: "Sticker sheet", document: sticker_sheet() },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::{RenderOptions, render_page};

    #[test]
    fn six_templates_all_render() {
        let templates = builtin();
        assert_eq!(templates.len(), 6);
        for template in templates {
            let svg = render_page(&template.document, 0, RenderOptions::default()).svg;
            assert!(svg.contains("<path"), "{}", template.name);
        }
    }

    #[test]
    fn page_sizes_match_the_names() {
        let templates = builtin();
        assert_eq!(templates[1].document.page.dimensions_mm(), (210.0, 148.0));
        assert_eq!(templates[3].document.page.dimensions_mm(), (85.0, 55.0));
        assert_eq!(templates[5].document.layout, Layout::Sticker { rows: 4, columns: 2 });
    }
}
