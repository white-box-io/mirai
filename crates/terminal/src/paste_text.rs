const BRACKET_END: &str = "\x1b[201~";

/// The bytes a paste sends. Inside bracketed paste only the end marker is removed (the program treats
/// the rest as plain text); without it any ESC would be read as a key, so those are dropped.
pub(super) fn paste_payload(text: &str, bracketed: bool) -> String {
    let normalized = text.replace("\r\n", "\r").replace('\n', "\r");
    if bracketed {
        format!("\x1b[200~{}\x1b[201~", remove_all(&normalized, BRACKET_END))
    } else {
        normalized.replace('\x1b', "")
    }
}

/// Removes the pattern until none is left, so a marker built from two halves cannot survive.
fn remove_all(text: &str, pattern: &str) -> String {
    let mut cleaned = text.to_string();
    while cleaned.contains(pattern) {
        cleaned = cleaned.replace(pattern, "");
    }
    cleaned
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn bracketed_paste_keeps_other_escapes() {
        assert_eq!(paste_payload("a\x1b[31mb", true), "\x1b[200~a\x1b[31mb\x1b[201~");
    }

    #[::core::prelude::v1::test]
    fn bracketed_paste_cannot_end_early() {
        assert_eq!(paste_payload("a\x1b[201~b", true), "\x1b[200~ab\x1b[201~");
        assert_eq!(paste_payload("a\x1b[2\x1b[201~01~b", true), "\x1b[200~ab\x1b[201~");
    }

    #[::core::prelude::v1::test]
    fn plain_paste_drops_escapes_and_fixes_newlines() {
        assert_eq!(paste_payload("a\x1bb\r\nc\nd", false), "ab\rc\rd");
    }
}
