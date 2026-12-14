//! Base64 and URL (percent) encoding and decoding of text.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;

pub(super) fn base64_encode(text: &str) -> String {
    STANDARD.encode(text.as_bytes())
}

/// Accepts the standard or the URL-safe alphabet, with or without padding and spaces.
pub(super) fn base64_decode(text: &str) -> Result<String, String> {
    let cleaned: String = text.chars().filter(|character| !character.is_whitespace()).collect::<String>().trim_end_matches('=').to_string();
    let bytes = base64::engine::general_purpose::STANDARD_NO_PAD
        .decode(&cleaned)
        .or_else(|_| base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(&cleaned))
        .map_err(|_| "This is not valid Base64".to_string())?;
    String::from_utf8(bytes).map_err(|_| "The bytes are not text (not UTF-8)".to_string())
}

fn is_unreserved(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~')
}

pub(super) fn url_encode(text: &str) -> String {
    text.bytes().map(|byte| if is_unreserved(byte) { (byte as char).to_string() } else { format!("%{byte:02X}") }).collect()
}

fn hex_value(byte: u8) -> Option<u8> {
    (byte as char).to_digit(16).map(|digit| digit as u8)
}

/// Decodes %XX sequences; "+" becomes a space like in a query string.
pub(super) fn url_decode(text: &str) -> Result<String, String> {
    let input = text.as_bytes();
    let mut bytes = Vec::with_capacity(input.len());
    let mut index = 0;
    while index < input.len() {
        match input[index] {
            b'%' => {
                let high = input.get(index + 1).copied().and_then(hex_value);
                let low = input.get(index + 2).copied().and_then(hex_value);
                let (Some(high), Some(low)) = (high, low) else { return Err("A % is not followed by two hex digits".to_string()) };
                bytes.push(high * 16 + low);
                index += 3;
            }
            b'+' => {
                bytes.push(b' ');
                index += 1;
            }
            byte => {
                bytes.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8(bytes).map_err(|_| "The bytes are not text (not UTF-8)".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn base64_round_trips_text_with_unicode() {
        let encoded = base64_encode("héllo wörld");
        assert_eq!(encoded, "aMOpbGxvIHfDtnJsZA==");
        assert_eq!(base64_decode(&encoded).unwrap(), "héllo wörld");
    }

    #[::core::prelude::v1::test]
    fn base64_decode_accepts_url_safe_missing_padding_and_spaces() {
        assert_eq!(base64_decode("aGk").unwrap(), "hi");
        assert_eq!(base64_decode("  aG\nk= ").unwrap(), "hi");
        assert_eq!(base64_decode("Pz8_").unwrap(), "???");
    }

    #[::core::prelude::v1::test]
    fn base64_decode_reports_bad_input() {
        assert!(base64_decode("***").is_err());
        assert!(base64_decode("/w==").is_err());
    }

    #[::core::prelude::v1::test]
    fn url_encoding_keeps_unreserved_and_escapes_the_rest() {
        assert_eq!(url_encode("a b&c=d/é~"), "a%20b%26c%3Dd%2F%C3%A9~");
        assert_eq!(url_decode("a%20b%26c%3Dd%2F%C3%A9~").unwrap(), "a b&c=d/é~");
    }

    #[::core::prelude::v1::test]
    fn url_decoding_handles_plus_and_bad_escapes() {
        assert_eq!(url_decode("a+b").unwrap(), "a b");
        assert!(url_decode("100%").is_err());
        assert!(url_decode("%zz").is_err());
        assert!(url_decode("%FF").is_err());
    }
}
