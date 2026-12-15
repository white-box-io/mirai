// Ported from rscode (https://github.com/rokartur/rscode, commit f8fa477fa15), Apache-2.0. Modified for Mirai.
//! Text file encodings the editor opens and saves back the same way: UTF-8, UTF-16, and VS Code's legacy encodings.

use encoding_rs::{EncoderResult, Encoding};

pub const UTF8: &str = "utf8";
pub const UTF8_WITH_BOM: &str = "utf8bom";
pub const UTF16BE: &str = "utf16be";
pub const UTF16LE: &str = "utf16le";

const UTF8_BOM: [u8; 3] = [0xEF, 0xBB, 0xBF];
const UTF16_LE_BOM: [u8; 2] = [0xFF, 0xFE];
const UTF16_BE_BOM: [u8; 2] = [0xFE, 0xFF];

/// Bytes looked at to tell binary from text (`ZERO_BYTE_DETECTION_BUFFER_MAX_LEN`).
const ZERO_BYTE_DETECTION_BUFFER_MAX_LEN: usize = 512;

/// An entry of `SUPPORTED_ENCODINGS`; the table is in VS Code's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SupportedEncoding {
    pub id: &'static str,
    pub label_long: &'static str,
    pub label_short: &'static str,
    pub encode_only: bool,
    pub alias: Option<&'static str>,
}

pub const SUPPORTED_ENCODINGS: [SupportedEncoding; 49] = [
    SupportedEncoding { id: "utf8", label_long: "UTF-8", label_short: "UTF-8", encode_only: false, alias: Some("utf8bom") },
    SupportedEncoding { id: "utf8bom", label_long: "UTF-8 with BOM", label_short: "UTF-8 with BOM", encode_only: true, alias: Some("utf8") },
    SupportedEncoding { id: "utf16le", label_long: "UTF-16 LE", label_short: "UTF-16 LE", encode_only: false, alias: None },
    SupportedEncoding { id: "utf16be", label_long: "UTF-16 BE", label_short: "UTF-16 BE", encode_only: false, alias: None },
    SupportedEncoding { id: "windows1252", label_long: "Western (Windows 1252)", label_short: "Windows 1252", encode_only: false, alias: None },
    SupportedEncoding { id: "iso88591", label_long: "Western (ISO 8859-1)", label_short: "ISO 8859-1", encode_only: false, alias: None },
    SupportedEncoding { id: "iso88593", label_long: "Western (ISO 8859-3)", label_short: "ISO 8859-3", encode_only: false, alias: None },
    SupportedEncoding { id: "iso885915", label_long: "Western (ISO 8859-15)", label_short: "ISO 8859-15", encode_only: false, alias: None },
    SupportedEncoding { id: "macroman", label_long: "Western (Mac Roman)", label_short: "Mac Roman", encode_only: false, alias: None },
    SupportedEncoding { id: "cp437", label_long: "DOS (CP 437)", label_short: "CP437", encode_only: false, alias: None },
    SupportedEncoding { id: "windows1256", label_long: "Arabic (Windows 1256)", label_short: "Windows 1256", encode_only: false, alias: None },
    SupportedEncoding { id: "iso88596", label_long: "Arabic (ISO 8859-6)", label_short: "ISO 8859-6", encode_only: false, alias: None },
    SupportedEncoding { id: "windows1257", label_long: "Baltic (Windows 1257)", label_short: "Windows 1257", encode_only: false, alias: None },
    SupportedEncoding { id: "iso88594", label_long: "Baltic (ISO 8859-4)", label_short: "ISO 8859-4", encode_only: false, alias: None },
    SupportedEncoding { id: "iso885914", label_long: "Celtic (ISO 8859-14)", label_short: "ISO 8859-14", encode_only: false, alias: None },
    SupportedEncoding { id: "windows1250", label_long: "Central European (Windows 1250)", label_short: "Windows 1250", encode_only: false, alias: None },
    SupportedEncoding { id: "iso88592", label_long: "Central European (ISO 8859-2)", label_short: "ISO 8859-2", encode_only: false, alias: None },
    SupportedEncoding { id: "cp852", label_long: "Central European (CP 852)", label_short: "CP 852", encode_only: false, alias: None },
    SupportedEncoding { id: "windows1251", label_long: "Cyrillic (Windows 1251)", label_short: "Windows 1251", encode_only: false, alias: None },
    SupportedEncoding { id: "cp866", label_long: "Cyrillic (CP 866)", label_short: "CP 866", encode_only: false, alias: None },
    SupportedEncoding { id: "cp1125", label_long: "Cyrillic (CP 1125)", label_short: "CP 1125", encode_only: false, alias: None },
    SupportedEncoding { id: "iso88595", label_long: "Cyrillic (ISO 8859-5)", label_short: "ISO 8859-5", encode_only: false, alias: None },
    SupportedEncoding { id: "koi8r", label_long: "Cyrillic (KOI8-R)", label_short: "KOI8-R", encode_only: false, alias: None },
    SupportedEncoding { id: "koi8u", label_long: "Cyrillic (KOI8-U)", label_short: "KOI8-U", encode_only: false, alias: None },
    SupportedEncoding { id: "iso885913", label_long: "Estonian (ISO 8859-13)", label_short: "ISO 8859-13", encode_only: false, alias: None },
    SupportedEncoding { id: "windows1253", label_long: "Greek (Windows 1253)", label_short: "Windows 1253", encode_only: false, alias: None },
    SupportedEncoding { id: "iso88597", label_long: "Greek (ISO 8859-7)", label_short: "ISO 8859-7", encode_only: false, alias: None },
    SupportedEncoding { id: "windows1255", label_long: "Hebrew (Windows 1255)", label_short: "Windows 1255", encode_only: false, alias: None },
    SupportedEncoding { id: "iso88598", label_long: "Hebrew (ISO 8859-8)", label_short: "ISO 8859-8", encode_only: false, alias: None },
    SupportedEncoding { id: "iso885910", label_long: "Nordic (ISO 8859-10)", label_short: "ISO 8859-10", encode_only: false, alias: None },
    SupportedEncoding { id: "iso885916", label_long: "Romanian (ISO 8859-16)", label_short: "ISO 8859-16", encode_only: false, alias: None },
    SupportedEncoding { id: "windows1254", label_long: "Turkish (Windows 1254)", label_short: "Windows 1254", encode_only: false, alias: None },
    SupportedEncoding { id: "iso88599", label_long: "Turkish (ISO 8859-9)", label_short: "ISO 8859-9", encode_only: false, alias: None },
    SupportedEncoding { id: "cp857", label_long: "Turkish (CP 857)", label_short: "CP 857", encode_only: false, alias: None },
    SupportedEncoding { id: "windows1258", label_long: "Vietnamese (Windows 1258)", label_short: "Windows 1258", encode_only: false, alias: None },
    SupportedEncoding { id: "gbk", label_long: "Simplified Chinese (GBK)", label_short: "GBK", encode_only: false, alias: None },
    SupportedEncoding { id: "gb18030", label_long: "Simplified Chinese (GB18030)", label_short: "GB18030", encode_only: false, alias: None },
    SupportedEncoding { id: "cp950", label_long: "Traditional Chinese (Big5)", label_short: "Big5", encode_only: false, alias: None },
    SupportedEncoding { id: "big5hkscs", label_long: "Traditional Chinese (Big5-HKSCS)", label_short: "Big5-HKSCS", encode_only: false, alias: None },
    SupportedEncoding { id: "shiftjis", label_long: "Japanese (Shift JIS)", label_short: "Shift JIS", encode_only: false, alias: None },
    SupportedEncoding { id: "eucjp", label_long: "Japanese (EUC-JP)", label_short: "EUC-JP", encode_only: false, alias: None },
    SupportedEncoding { id: "euckr", label_long: "Korean (EUC-KR)", label_short: "EUC-KR", encode_only: false, alias: None },
    SupportedEncoding { id: "windows874", label_long: "Thai (Windows 874)", label_short: "Windows 874", encode_only: false, alias: None },
    SupportedEncoding { id: "iso885911", label_long: "Latin/Thai (ISO 8859-11)", label_short: "ISO 8859-11", encode_only: false, alias: None },
    SupportedEncoding { id: "koi8ru", label_long: "Cyrillic (KOI8-RU)", label_short: "KOI8-RU", encode_only: false, alias: None },
    SupportedEncoding { id: "koi8t", label_long: "Tajik (KOI8-T)", label_short: "KOI8-T", encode_only: false, alias: None },
    SupportedEncoding { id: "gb2312", label_long: "Simplified Chinese (GB 2312)", label_short: "GB 2312", encode_only: false, alias: None },
    SupportedEncoding { id: "cp865", label_long: "Nordic DOS (CP 865)", label_short: "CP 865", encode_only: false, alias: None },
    SupportedEncoding { id: "cp850", label_long: "Western European DOS (CP 850)", label_short: "CP 850", encode_only: false, alias: None },
];

/// The upper halves (bytes 0x80 to 0xFF) of the single-byte encodings of `SUPPORTED_ENCODINGS` WHATWG does not define,
/// from iconv-lite 0.7.2 `sbcs-data-generated.js`.
const DOS_TABLES: [(&str, &str); 8] = [
    ("cp437", "ÇüéâäàåçêëèïîìÄÅÉæÆôöòûùÿÖÜ¢£¥₧ƒáíóúñÑªº¿⌐¬½¼¡«»░▒▓│┤╡╢╖╕╣║╗╝╜╛┐└┴┬├─┼╞╟╚╔╩╦╠═╬╧╨╤╥╙╘╒╓╫╪┘┌█▄▌▐▀αßΓπΣσµτΦΘΩδ∞φε∩≡±≥≤⌠⌡÷≈°∙·√ⁿ²■\u{00A0}"),
    ("cp850", "ÇüéâäàåçêëèïîìÄÅÉæÆôöòûùÿÖÜø£Ø×ƒáíóúñÑªº¿®¬½¼¡«»░▒▓│┤ÁÂÀ©╣║╗╝¢¥┐└┴┬├─┼ãÃ╚╔╩╦╠═╬¤ðÐÊËÈıÍÎÏ┘┌█▄¦Ì▀ÓßÔÒõÕµþÞÚÛÙýÝ¯´\u{00AD}±‗¾¶§÷¸°¨·¹³²■\u{00A0}"),
    ("cp852", "ÇüéâäůćçłëŐőîŹÄĆÉĹĺôöĽľŚśÖÜŤťŁ×čáíóúĄąŽžĘę¬źČş«»░▒▓│┤ÁÂĚŞ╣║╗╝Żż┐└┴┬├─┼Ăă╚╔╩╦╠═╬¤đĐĎËďŇÍÎě┘┌█▄ŢŮ▀ÓßÔŃńňŠšŔÚŕŰýÝţ´\u{00AD}˝˛ˇ˘§÷¸°¨˙űŘř■\u{00A0}"),
    ("cp857", "ÇüéâäàåçêëèïîıÄÅÉæÆôöòûùİÖÜø£ØŞşáíóúñÑĞğ¿®¬½¼¡«»░▒▓│┤ÁÂÀ©╣║╗╝¢¥┐└┴┬├─┼ãÃ╚╔╩╦╠═╬¤ºªÊËÈ\u{FFFD}ÍÎÏ┘┌█▄¦Ì▀ÓßÔÒõÕµ\u{FFFD}×ÚÛÙìÿ¯´\u{00AD}±\u{FFFD}¾¶§÷¸°¨·¹³²■\u{00A0}"),
    ("cp865", "ÇüéâäàåçêëèïîìÄÅÉæÆôöòûùÿÖÜø£Ø₧ƒáíóúñÑªº¿⌐¬½¼¡«¤░▒▓│┤╡╢╖╕╣║╗╝╜╛┐└┴┬├─┼╞╟╚╔╩╦╠═╬╧╨╤╥╙╘╒╓╫╪┘┌█▄▌▐▀αßΓπΣσµτΦΘΩδ∞φε∩≡±≥≤⌠⌡÷≈°∙·√ⁿ²■\u{00A0}"),
    ("cp1125", "АБВГДЕЖЗИЙКЛМНОПРСТУФХЦЧШЩЪЫЬЭЮЯабвгдежзийклмноп░▒▓│┤╡╢╖╕╣║╗╝╜╛┐└┴┬├─┼╞╟╚╔╩╦╠═╬╧╨╤╥╙╘╒╓╫╪┘┌█▄▌▐▀рстуфхцчшщъыьэюяЁёҐґЄєІіЇї·√№¤■\u{00A0}"),
    ("koi8ru", "─│┌┐└┘├┤┬┴┼▀▄█▌▐░▒▓⌠■∙√≈≤≥\u{00A0}⌡°²·÷═║╒ёє╔ії╗╘╙╚╛ґў╞╟╠╡ЁЄ╣ІЇ╦╧╨╩╪ҐЎ©юабцдефгхийклмнопярстужвьызшэщчъЮАБЦДЕФГХИЙКЛМНОПЯРСТУЖВЬЫЗШЭЩЧЪ"),
    ("koi8t", "қғ‚Ғ„…†‡\u{FFFD}‰ҳ‹ҲҷҶ\u{FFFD}Қ‘’“”•–—\u{FFFD}™\u{FFFD}›\u{FFFD}\u{FFFD}\u{FFFD}\u{FFFD}\u{FFFD}ӯӮё¤ӣ¦§\u{FFFD}\u{FFFD}\u{FFFD}«¬\u{00AD}®\u{FFFD}°±²Ё\u{FFFD}Ӣ¶·\u{FFFD}№\u{FFFD}»\u{FFFD}\u{FFFD}\u{FFFD}©юабцдефгхийклмнопярстужвьызшэщчъЮАБЦДЕФГХИЙКЛМНОПЯРСТУЖВЬЫЗШЭЩЧЪ"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextEncoding {
    pub id: &'static str,
    pub bom: bool,
}

impl Default for TextEncoding {
    fn default() -> Self {
        Self::UTF8
    }
}

impl TextEncoding {
    pub const UTF8: Self = Self { id: UTF8, bom: false };
    pub const UTF8_BOM: Self = Self { id: UTF8_WITH_BOM, bom: true };
    pub const UTF16LE: Self = Self { id: UTF16LE, bom: true };
    pub const UTF16BE: Self = Self { id: UTF16BE, bom: true };

    pub fn label(&self) -> &'static str {
        if self.id == UTF8 && self.bom {
            return "UTF-8 with BOM";
        }
        SUPPORTED_ENCODINGS
            .iter()
            .find(|entry| entry.id == self.id)
            .map_or(self.id, |entry| entry.label_long)
    }

    pub fn all() -> &'static [SupportedEncoding] {
        &SUPPORTED_ENCODINGS
    }
}

/// `detectEncodingByBOMFromBuffer`.
#[cfg(test)]
pub fn detect_by_bom(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&UTF16_BE_BOM) {
        return Some(UTF16BE);
    }
    if bytes.starts_with(&UTF16_LE_BOM) {
        return Some(UTF16LE);
    }
    bytes.starts_with(&UTF8_BOM).then_some(UTF8_WITH_BOM)
}

/// The encodings a BOM is enforced for when writing (`getPreferredWriteEncoding`).
pub fn has_bom(encoding: &str) -> bool {
    [UTF16BE, UTF16LE, UTF8_WITH_BOM].contains(&encoding)
}

/// The text and its encoding; None when the bytes are not valid text (binary file).
pub fn decode(bytes: Vec<u8>) -> Option<(String, TextEncoding)> {
    if let Some(body) = bytes.strip_prefix(&UTF8_BOM) {
        let text = std::str::from_utf8(body).ok()?.to_string();
        return (!text.contains('\0')).then_some((text, TextEncoding::UTF8_BOM));
    }
    if let Some(body) = bytes.strip_prefix(&UTF16_LE_BOM) {
        let text = decode_utf16(body, u16::from_le_bytes)?;
        return (!text.contains('\0')).then_some((text, TextEncoding::UTF16LE));
    }
    if let Some(body) = bytes.strip_prefix(&UTF16_BE_BOM) {
        let text = decode_utf16(body, u16::from_be_bytes)?;
        return (!text.contains('\0')).then_some((text, TextEncoding::UTF16BE));
    }

    let bytes = match String::from_utf8(bytes) {
        Ok(text) => return (!text.contains('\0')).then_some((text, TextEncoding::UTF8)),
        Err(err) => err.into_bytes(),
    };

    if bytes.iter().take(ZERO_BYTE_DETECTION_BUFFER_MAX_LEN).any(|&byte| byte == 0) {
        return None;
    }

    let mut detector = chardetng::EncodingDetector::new();
    detector.feed(&bytes, true);
    let guessed = detector.guess(None, true);
    let (id, encoding) = id_for_encoding_rs(guessed)
        .map_or(("windows1252", encoding_rs::WINDOWS_1252), |id| (id, guessed));
    let (text, _, _) = encoding.decode(&bytes);
    (!text.contains('\0')).then_some((text.into_owned(), TextEncoding { id, bom: false }))
}

/// Decode `bytes` with a chosen VS Code encoding id (for "Reopen with encoding").
pub fn decode_as(bytes: &[u8], id: &str) -> String {
    match codec(id).unwrap_or(Codec::Whatwg(encoding_rs::UTF_8)) {
        Codec::Whatwg(encoding) => {
            let mut decoder = encoding.new_decoder_with_bom_removal();
            let mut text = String::with_capacity(decoder.max_utf8_buffer_length(bytes.len()).expect("chunk fits in memory"));
            let _ = decoder.decode_to_string(bytes, &mut text, true);
            text
        }
        Codec::Table(upper) => {
            let upper: Vec<char> = upper.chars().collect();
            bytes.iter().map(|&byte| if byte < 0x80 { byte as char } else { upper[byte as usize - 0x80] }).collect()
        }
    }
}

fn decode_utf16(body: &[u8], unit_from_bytes: fn([u8; 2]) -> u16) -> Option<String> {
    if body.len() % 2 != 0 {
        return None;
    }
    let units = body.chunks_exact(2).map(|pair| unit_from_bytes([pair[0], pair[1]]));
    char::decode_utf16(units).collect::<Result<String, _>>().ok()
}

/// `text` in `encoding`, with BOM first when `encoding.bom` is true.
///
/// Characters the target encoding cannot represent become `?`, matching rscode / iconv-lite.
/// An unknown encoding id falls back to UTF-8.
pub fn encode(text: &str, encoding: TextEncoding) -> Vec<u8> {
    let mut bytes = Vec::new();
    let add_bom = encoding.bom || has_bom(encoding.id);
    match codec(encoding.id).unwrap_or(Codec::Whatwg(encoding_rs::UTF_8)) {
        Codec::Whatwg(enc) if enc == encoding_rs::UTF_8 => {
            if add_bom {
                bytes.extend(UTF8_BOM);
            }
            bytes.extend(text.as_bytes());
        }
        // encoding_rs has no UTF-16 encoder; keep Mirai's own UTF-16 encoding.
        Codec::Whatwg(enc) if enc == encoding_rs::UTF_16LE => {
            if add_bom {
                bytes.extend(UTF16_LE_BOM);
            }
            bytes.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
        }
        Codec::Whatwg(enc) if enc == encoding_rs::UTF_16BE => {
            if add_bom {
                bytes.extend(UTF16_BE_BOM);
            }
            bytes.extend(text.encode_utf16().flat_map(u16::to_be_bytes));
        }
        Codec::Whatwg(enc) => {
            let mut encoder = enc.new_encoder();
            let mut rest = text;
            loop {
                let (result, read) = encoder.encode_from_utf8_to_vec_without_replacement(rest, &mut bytes, true);
                rest = &rest[read..];
                match result {
                    EncoderResult::InputEmpty => break,
                    EncoderResult::OutputFull => bytes.reserve(encoder.max_buffer_length_from_utf8_without_replacement(rest.len()).expect("text fits in memory")),
                    EncoderResult::Unmappable(_) => bytes.push(b'?'),
                }
            }
        }
        Codec::Table(upper) => {
            for ch in text.chars() {
                if ch.is_ascii() {
                    bytes.push(ch as u8);
                } else if let Some(position) = upper.chars().position(|mapped| mapped == ch && mapped != '\u{FFFD}') {
                    bytes.push(0x80 + position as u8);
                } else {
                    bytes.push(b'?');
                }
            }
        }
    }
    bytes
}

fn id_for_encoding_rs(encoding: &'static Encoding) -> Option<&'static str> {
    if encoding == encoding_rs::BIG5 {
        return Some("big5hkscs");
    }
    SUPPORTED_ENCODINGS.iter().find_map(|entry| match codec(entry.id) {
        Some(Codec::Whatwg(candidate)) if candidate == encoding => Some(entry.id),
        _ => None,
    })
}

enum Codec {
    Whatwg(&'static Encoding),
    /// The upper half of a single-byte encoding; the lower half is ASCII.
    Table(&'static str),
}

/// The codec of a VS Code encoding id or an iconv-lite name; iconv-lite compares names lowercased with only their
/// letters and digits (`_canonicalizeEncoding`).
fn codec(encoding: &str) -> Option<Codec> {
    let name: String = encoding.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_ascii_lowercase();
    if let Some((_, upper)) = DOS_TABLES.iter().find(|(id, _)| *id == name) {
        return Some(Codec::Table(upper));
    }
    let label = match name.as_str() {
        UTF8_WITH_BOM => UTF8.to_string(),
        "cp950" | "windows950" | "ms950" | "950" => "big5".to_string(),
        _ => to_canonical_name(&name),
    };
    Encoding::for_label(label.as_bytes()).filter(|found| *found != encoding_rs::REPLACEMENT).map(Codec::Whatwg)
}

/// `toCanonicalName`: the WHATWG label of a VS Code encoding id.
fn to_canonical_name(name: &str) -> String {
    let label = match name {
        "shiftjis" => "shift-jis",
        "utf16le" => "utf-16le",
        "utf16be" => "utf-16be",
        "big5hkscs" => "big5-hkscs",
        "eucjp" => "euc-jp",
        "euckr" => "euc-kr",
        "koi8r" => "koi8-r",
        "koi8u" => "koi8-u",
        "macroman" => "x-mac-roman",
        // WHATWG knows `iso-8859-16` but not `iso885916`.
        _ if name.starts_with("iso8859") => return format!("iso-8859-{}", &name["iso8859".len()..]),
        _ => return name.strip_prefix("windows").map_or(name.to_string(), |number| format!("windows-{number}")),
    };
    label.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn plain_utf8_stays_plain() {
        assert_eq!(decode(b"a\r\nb".to_vec()), Some(("a\r\nb".to_string(), TextEncoding::UTF8)));
        assert_eq!(decode(b"a\0b".to_vec()), None);
    }

    #[::core::prelude::v1::test]
    fn utf8_bom_is_removed_and_written_back() {
        let bytes = [UTF8_BOM.as_slice(), "h\u{e9}".as_bytes()].concat();
        let (text, encoding) = decode(bytes.clone()).unwrap();
        assert_eq!((text.as_str(), encoding), ("h\u{e9}", TextEncoding::UTF8_BOM));
        assert_eq!(encode(&text, encoding), bytes);
    }

    #[::core::prelude::v1::test]
    fn utf16_round_trips_in_both_byte_orders() {
        for encoding in [TextEncoding::UTF16LE, TextEncoding::UTF16BE] {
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

    #[::core::prelude::v1::test]
    fn windows_1252_cafe_round_trips() {
        let bytes = b"caf\xE9".to_vec();
        let (text, encoding) = decode(bytes.clone()).unwrap();
        assert_eq!(text, "café");
        assert_eq!(encoding, TextEncoding { id: "windows1252", bom: false });
        assert_eq!(encode(&text, encoding), bytes);
    }

    #[::core::prelude::v1::test]
    fn shift_jis_round_trips() {
        let shift_jis = TextEncoding { id: "shiftjis", bom: false };
        // Detection needs a sentence or so; a single word is too short to tell Shift JIS from a Windows code page.
        let sample = "日本語のテキストファイルです。これは文字コードを判定するためのテストです。";
        let bytes = encode(sample, shift_jis);
        let (text, found) = decode(bytes.clone()).unwrap();
        assert_eq!(text, sample);
        assert_eq!(found, shift_jis);
        assert_eq!(encode(&text, found), bytes);
    }

    #[::core::prelude::v1::test]
    fn reopen_with_an_encoding_decodes_as_asked() {
        let bytes = encode("日本語", TextEncoding { id: "shiftjis", bom: false });
        assert_eq!(decode_as(&bytes, "shiftjis"), "日本語");
        assert_eq!(decode_as(&[0x80], "cp437"), "Ç");
    }

    #[::core::prelude::v1::test]
    fn zero_byte_file_is_binary() {
        assert_eq!(decode(vec![0x00, 0xFF, 0x41]), None);
        assert_eq!(decode(b"hello\0world".to_vec()), None);
    }

    #[::core::prelude::v1::test]
    fn encode_missing_char_in_windows_1252_becomes_question_mark() {
        let win1252 = TextEncoding { id: "windows1252", bom: false };
        assert_eq!(encode("Hello \u{4E16}", win1252), b"Hello ?");
    }
}
