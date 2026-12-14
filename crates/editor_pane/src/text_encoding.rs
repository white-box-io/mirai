//! Text file encodings the editor opens and saves back the same way: UTF-8 (with or without BOM) and UTF-16 with BOM.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextEncoding {
    #[default]
    Utf8,
    Utf8Bom,
    Utf16Le,
    Utf16Be,
}

const UTF8_BOM: [u8; 3] = [0xEF, 0xBB, 0xBF];
const UTF16_LE_BOM: [u8; 2] = [0xFF, 0xFE];
const UTF16_BE_BOM: [u8; 2] = [0xFE, 0xFF];

/// The text and its encoding; None when the bytes are not valid text (binary file).
pub fn decode(bytes: Vec<u8>) -> Option<(String, TextEncoding)> {
    let (text, encoding) = if let Some(body) = bytes.strip_prefix(&UTF8_BOM) {
        (std::str::from_utf8(body).ok()?.to_string(), TextEncoding::Utf8Bom)
    } else if let Some(body) = bytes.strip_prefix(&UTF16_LE_BOM) {
        (decode_utf16(body, u16::from_le_bytes)?, TextEncoding::Utf16Le)
    } else if let Some(body) = bytes.strip_prefix(&UTF16_BE_BOM) {
        (decode_utf16(body, u16::from_be_bytes)?, TextEncoding::Utf16Be)
    } else {
        (String::from_utf8(bytes).ok()?, TextEncoding::Utf8)
    };
    (!text.contains('\0')).then_some((text, encoding))
}

fn decode_utf16(body: &[u8], unit_from_bytes: fn([u8; 2]) -> u16) -> Option<String> {
    if body.len() % 2 != 0 {
        return None;
    }
    let units = body.chunks_exact(2).map(|pair| unit_from_bytes([pair[0], pair[1]]));
    char::decode_utf16(units).collect::<Result<String, _>>().ok()
}

pub fn encode(text: &str, encoding: TextEncoding) -> Vec<u8> {
    match encoding {
        TextEncoding::Utf8 => text.as_bytes().to_vec(),
        TextEncoding::Utf8Bom => [UTF8_BOM.as_slice(), text.as_bytes()].concat(),
        TextEncoding::Utf16Le => encode_utf16(text, &UTF16_LE_BOM, u16::to_le_bytes),
        TextEncoding::Utf16Be => encode_utf16(text, &UTF16_BE_BOM, u16::to_be_bytes),
    }
}

fn encode_utf16(text: &str, bom: &[u8], bytes_from_unit: fn(u16) -> [u8; 2]) -> Vec<u8> {
    let mut bytes = bom.to_vec();
    bytes.extend(text.encode_utf16().flat_map(bytes_from_unit));
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn plain_utf8_stays_plain() {
        assert_eq!(decode(b"a\r\nb".to_vec()), Some(("a\r\nb".to_string(), TextEncoding::Utf8)));
        assert_eq!(decode(vec![0xFF, 0x41]), None);
        assert_eq!(decode(b"a\0b".to_vec()), None);
    }

    #[::core::prelude::v1::test]
    fn utf8_bom_is_removed_and_written_back() {
        let bytes = [UTF8_BOM.as_slice(), "h\u{e9}".as_bytes()].concat();
        let (text, encoding) = decode(bytes.clone()).unwrap();
        assert_eq!((text.as_str(), encoding), ("h\u{e9}", TextEncoding::Utf8Bom));
        assert_eq!(encode(&text, encoding), bytes);
    }

    #[::core::prelude::v1::test]
    fn utf16_round_trips_in_both_byte_orders() {
        for encoding in [TextEncoding::Utf16Le, TextEncoding::Utf16Be] {
            let bytes = encode("line one\r\n\u{1f600} \u{e9}", encoding);
            let (text, found) = decode(bytes.clone()).unwrap();
            assert_eq!((text.as_str(), found), ("line one\r\n\u{1f600} \u{e9}", encoding));
            assert_eq!(encode(&text, found), bytes);
        }
    }

    #[::core::prelude::v1::test]
    fn broken_utf16_is_binary() {
        assert_eq!(decode(vec![0xFF, 0xFE, 0x41]), None);
        assert_eq!(decode(vec![0xFF, 0xFE, 0x00, 0xD8, 0x41, 0x00]), None);
    }
}
