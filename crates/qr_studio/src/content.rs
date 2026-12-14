//! What a QR code says. One small builder per kind, escaped the way each format requires.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum WifiSecurity {
    #[default]
    Wpa,
    Wep,
    None,
}

impl WifiSecurity {
    pub const ALL: [WifiSecurity; 3] = [WifiSecurity::Wpa, WifiSecurity::Wep, WifiSecurity::None];

    pub fn label(self) -> &'static str {
        match self {
            WifiSecurity::Wpa => "WPA",
            WifiSecurity::Wep => "WEP",
            WifiSecurity::None => "None",
        }
    }

    fn code(self) -> &'static str {
        match self {
            WifiSecurity::Wpa => "WPA",
            WifiSecurity::Wep => "WEP",
            WifiSecurity::None => "nopass",
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum QrContent {
    Link { url: String },
    Wifi { ssid: String, password: String, security: WifiSecurity, hidden: bool },
    Contact { name: String, phone: String, email: String, organisation: String, url: String },
    Upi { address: String, payee: String, amount: String },
    Whatsapp { number: String, message: String },
    Email { address: String, subject: String, body: String },
    Phone { number: String },
    Text { text: String },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ContentKind {
    Link,
    Wifi,
    Contact,
    Upi,
    Whatsapp,
    Email,
    Phone,
    Text,
}

impl ContentKind {
    pub const ALL: [ContentKind; 8] = [ContentKind::Link, ContentKind::Wifi, ContentKind::Contact, ContentKind::Upi, ContentKind::Whatsapp, ContentKind::Email, ContentKind::Phone, ContentKind::Text];

    pub fn label(self) -> &'static str {
        match self {
            ContentKind::Link => "Link",
            ContentKind::Wifi => "Wi-Fi",
            ContentKind::Contact => "Contact",
            ContentKind::Upi => "UPI pay",
            ContentKind::Whatsapp => "WhatsApp",
            ContentKind::Email => "Email",
            ContentKind::Phone => "Phone",
            ContentKind::Text => "Text",
        }
    }

    pub fn empty(self) -> QrContent {
        let blank = String::new;
        match self {
            ContentKind::Link => QrContent::Link { url: blank() },
            ContentKind::Wifi => QrContent::Wifi { ssid: blank(), password: blank(), security: WifiSecurity::Wpa, hidden: false },
            ContentKind::Contact => QrContent::Contact { name: blank(), phone: blank(), email: blank(), organisation: blank(), url: blank() },
            ContentKind::Upi => QrContent::Upi { address: blank(), payee: blank(), amount: blank() },
            ContentKind::Whatsapp => QrContent::Whatsapp { number: blank(), message: blank() },
            ContentKind::Email => QrContent::Email { address: blank(), subject: blank(), body: blank() },
            ContentKind::Phone => QrContent::Phone { number: blank() },
            ContentKind::Text => QrContent::Text { text: blank() },
        }
    }
}

impl QrContent {
    pub fn kind(&self) -> ContentKind {
        match self {
            QrContent::Link { .. } => ContentKind::Link,
            QrContent::Wifi { .. } => ContentKind::Wifi,
            QrContent::Contact { .. } => ContentKind::Contact,
            QrContent::Upi { .. } => ContentKind::Upi,
            QrContent::Whatsapp { .. } => ContentKind::Whatsapp,
            QrContent::Email { .. } => ContentKind::Email,
            QrContent::Phone { .. } => ContentKind::Phone,
            QrContent::Text { .. } => ContentKind::Text,
        }
    }

    /// The text that goes into the QR code.
    pub fn build(&self) -> String {
        match self {
            QrContent::Link { url } => link_text(url),
            QrContent::Wifi { ssid, password, security, hidden } => wifi_text(ssid, password, *security, *hidden),
            QrContent::Contact { name, phone, email, organisation, url } => vcard_text(name, phone, email, organisation, url),
            QrContent::Upi { address, payee, amount } => upi_text(address, payee, amount),
            QrContent::Whatsapp { number, message } => whatsapp_text(number, message),
            QrContent::Email { address, subject, body } => mailto_text(address, subject, body),
            QrContent::Phone { number } => format!("tel:{}", phone_digits(number)),
            QrContent::Text { text } => text.clone(),
        }
    }
}

fn link_text(url: &str) -> String {
    let url = url.trim();
    if url.is_empty() || url.contains("://") || url.starts_with("mailto:") || url.starts_with("tel:") { url.to_string() } else { format!("https://{url}") }
}

fn wifi_escape(text: &str) -> String {
    let mut escaped = String::new();
    for character in text.chars() {
        if matches!(character, '\\' | ';' | ',' | ':' | '"') {
            escaped.push('\\');
        }
        escaped.push(character);
    }
    escaped
}

fn wifi_text(ssid: &str, password: &str, security: WifiSecurity, hidden: bool) -> String {
    let mut text = format!("WIFI:T:{};S:{};", security.code(), wifi_escape(ssid));
    if security != WifiSecurity::None {
        text.push_str(&format!("P:{};", wifi_escape(password)));
    }
    if hidden {
        text.push_str("H:true;");
    }
    text.push(';');
    text
}

fn vcard_escape(text: &str) -> String {
    text.replace('\\', "\\\\").replace(';', "\\;").replace(',', "\\,").replace("\r\n", "\\n").replace('\n', "\\n")
}

fn vcard_text(name: &str, phone: &str, email: &str, organisation: &str, url: &str) -> String {
    let mut lines = vec!["BEGIN:VCARD".to_string(), "VERSION:3.0".to_string(), format!("N:{};;;;", vcard_escape(name)), format!("FN:{}", vcard_escape(name))];
    if !organisation.trim().is_empty() {
        lines.push(format!("ORG:{}", vcard_escape(organisation.trim())));
    }
    if !phone.trim().is_empty() {
        lines.push(format!("TEL:{}", vcard_escape(phone.trim())));
    }
    if !email.trim().is_empty() {
        lines.push(format!("EMAIL:{}", vcard_escape(email.trim())));
    }
    if !url.trim().is_empty() {
        lines.push(format!("URL:{}", vcard_escape(url.trim())));
    }
    lines.push("END:VCARD".to_string());
    lines.join("\n")
}

fn upi_text(address: &str, payee: &str, amount: &str) -> String {
    let mut text = format!("upi://pay?pa={}&pn={}", percent_encode(address.trim()), percent_encode(payee.trim()));
    if !amount.trim().is_empty() {
        text.push_str(&format!("&am={}", percent_encode(amount.trim())));
    }
    text.push_str("&cu=INR");
    text
}

fn whatsapp_text(number: &str, message: &str) -> String {
    let mut text = format!("https://wa.me/{}", phone_digits(number).trim_start_matches('+'));
    if !message.is_empty() {
        text.push_str(&format!("?text={}", percent_encode(message)));
    }
    text
}

fn mailto_text(address: &str, subject: &str, body: &str) -> String {
    let mut parts = Vec::new();
    if !subject.is_empty() {
        parts.push(format!("subject={}", percent_encode(subject)));
    }
    if !body.is_empty() {
        parts.push(format!("body={}", percent_encode(body)));
    }
    let query = if parts.is_empty() { String::new() } else { format!("?{}", parts.join("&")) };
    format!("mailto:{}{}", address.trim(), query)
}

/// Digits and a leading plus only.
fn phone_digits(number: &str) -> String {
    number.trim().chars().enumerate().filter(|(index, character)| character.is_ascii_digit() || (*index == 0 && *character == '+')).map(|(_, character)| character).collect()
}

fn percent_encode(text: &str) -> String {
    let mut encoded = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            encoded.push(byte as char);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wifi_escapes_special_characters() {
        let text = QrContent::Wifi { ssid: "Cafe;One".into(), password: "pa:ss,\"w\\d".into(), security: WifiSecurity::Wpa, hidden: false }.build();
        assert_eq!(text, "WIFI:T:WPA;S:Cafe\\;One;P:pa\\:ss\\,\\\"w\\\\d;;");
    }

    #[test]
    fn wifi_open_network_has_no_password_and_hidden_flag() {
        let text = QrContent::Wifi { ssid: "Guest".into(), password: "ignored".into(), security: WifiSecurity::None, hidden: true }.build();
        assert_eq!(text, "WIFI:T:nopass;S:Guest;H:true;;");
    }

    #[test]
    fn vcard_has_fields_and_escapes() {
        let text = QrContent::Contact { name: "Doe, Jane".into(), phone: "+91 98765".into(), email: "j@x.com".into(), organisation: "Acme; Inc".into(), url: "https://x.com".into() }.build();
        assert!(text.starts_with("BEGIN:VCARD\nVERSION:3.0\n"));
        assert!(text.contains("FN:Doe\\, Jane"));
        assert!(text.contains("ORG:Acme\\; Inc"));
        assert!(text.contains("TEL:+91 98765"));
        assert!(text.ends_with("END:VCARD"));
    }

    #[test]
    fn upi_has_currency_and_encoded_name() {
        let text = QrContent::Upi { address: "shop@upi".into(), payee: "Ram & Sons".into(), amount: "99.50".into() }.build();
        assert_eq!(text, "upi://pay?pa=shop%40upi&pn=Ram%20%26%20Sons&am=99.50&cu=INR");
        let open = QrContent::Upi { address: "a@b".into(), payee: "A".into(), amount: String::new() }.build();
        assert!(!open.contains("am="));
    }

    #[test]
    fn whatsapp_and_phone_keep_digits_only() {
        assert_eq!(QrContent::Whatsapp { number: "+91 98765-43210".into(), message: "Hi there".into() }.build(), "https://wa.me/919876543210?text=Hi%20there");
        assert_eq!(QrContent::Phone { number: "+91 (987) 65".into() }.build(), "tel:+9198765");
    }

    #[test]
    fn mailto_encodes_subject_and_body() {
        let text = QrContent::Email { address: "a@b.com".into(), subject: "Hello World".into(), body: "Line1\nLine2".into() }.build();
        assert_eq!(text, "mailto:a@b.com?subject=Hello%20World&body=Line1%0ALine2");
        assert_eq!(QrContent::Email { address: "a@b.com".into(), subject: String::new(), body: String::new() }.build(), "mailto:a@b.com");
    }

    #[test]
    fn link_gets_https_when_scheme_missing() {
        assert_eq!(QrContent::Link { url: "example.com/a".into() }.build(), "https://example.com/a");
        assert_eq!(QrContent::Link { url: "http://x.io".into() }.build(), "http://x.io");
    }
}
