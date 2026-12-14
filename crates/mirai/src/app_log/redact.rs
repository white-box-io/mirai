//! Masks likely secrets in a log line before it is written to disk.

const MASK: &str = "[REDACTED]";
const MIN_KEY_LENGTH: usize = 32;
const KEY_NAMES: &[&str] = &["api_key", "apikey", "api-key", "token", "password", "passwd", "secret"];
const KEY_PREFIXES: &[&str] = &["sk-", "nvapi-", "ghp_", "AIza"];

pub fn redact(line: &str) -> String {
    let mut masked = mask_bearer(line);
    for key_name in KEY_NAMES {
        masked = mask_key_values(&masked, key_name);
    }
    mask_key_like_words(&masked)
}

fn is_value_end(character: char) -> bool {
    character.is_whitespace() || matches!(character, '"' | '\'' | '&' | ',' | ';' | '}' | ')')
}

fn mask_bearer(line: &str) -> String {
    mask_values_after(line, "bearer ", false)
}

fn mask_key_values(line: &str, key_name: &str) -> String {
    mask_values_after(line, key_name, true)
}

/// Replaces the value that follows each `marker` (ASCII case-insensitive).
/// With `needs_separator`, the value must follow `=` or `:` (quotes and spaces allowed around it).
fn mask_values_after(line: &str, marker: &str, needs_separator: bool) -> String {
    let lowercase = line.to_ascii_lowercase();
    let mut result = String::with_capacity(line.len());
    let mut position = 0;
    while let Some(found) = lowercase[position..].find(marker) {
        let value_start = position + found + marker.len();
        result.push_str(&line[position..value_start]);
        position = value_start;
        let Some(start) = value_start_after(line, value_start, needs_separator) else { continue };
        let length = line[start..].find(is_value_end).unwrap_or(line.len() - start);
        if length == 0 {
            continue;
        }
        result.push_str(&line[position..start]);
        result.push_str(MASK);
        position = start + length;
    }
    result.push_str(&line[position..]);
    result
}

fn value_start_after(line: &str, from: usize, needs_separator: bool) -> Option<usize> {
    let rest = &line[from..];
    if !needs_separator {
        return Some(from);
    }
    let after_quote = rest.trim_start_matches(['"', '\'']);
    let after_separator = after_quote.strip_prefix('=').or_else(|| after_quote.strip_prefix(':'))?;
    let value = after_separator.trim_start_matches([' ', '"', '\'']);
    Some(line.len() - value.len())
}

fn is_key_character(character: char) -> bool {
    character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '+' | '/' | '=')
}

fn mask_key_like_words(line: &str) -> String {
    let mut result = String::with_capacity(line.len());
    let mut word = String::new();
    for character in line.chars() {
        if is_key_character(character) {
            word.push(character);
            continue;
        }
        push_word(&mut result, &word);
        word.clear();
        result.push(character);
    }
    push_word(&mut result, &word);
    result
}

fn push_word(result: &mut String, word: &str) {
    if looks_like_key(word) {
        result.push_str(MASK);
    } else {
        result.push_str(word);
    }
}

fn looks_like_key(word: &str) -> bool {
    has_key_prefix(word) || is_long_hex_or_base64(word)
}

fn has_key_prefix(word: &str) -> bool {
    KEY_PREFIXES.iter().any(|prefix| word.starts_with(prefix) && word.len() >= prefix.len() + 8)
}

fn is_long_hex_or_base64(word: &str) -> bool {
    word.len() >= MIN_KEY_LENGTH && word.chars().any(|character| character.is_ascii_digit()) && word.chars().any(|character| character.is_ascii_alphabetic())
}

#[cfg(test)]
mod tests {
    use super::redact;

    #[::core::prelude::v1::test]
    fn masks_known_key_prefixes() {
        for secret in ["sk-abcdefghijklmnop", "nvapi-abcdefghijklmnop", "ghp_abcdefghijklmnop12", "AIzaSyabcdefghijklmnop"] {
            let masked = redact(&format!("using {secret} now"));
            assert_eq!(masked, "using [REDACTED] now", "{secret}");
        }
    }

    #[::core::prelude::v1::test]
    fn masks_bearer_tokens() {
        assert_eq!(redact("Authorization: Bearer abc.def-123"), "Authorization: Bearer [REDACTED]");
        assert_eq!(redact("header bearer xyz"), "header bearer [REDACTED]");
    }

    #[::core::prelude::v1::test]
    fn masks_named_values() {
        assert_eq!(redact("url?api_key=abc123&x=1"), "url?api_key=[REDACTED]&x=1");
        assert_eq!(redact("password: hunter2 ok"), "password: [REDACTED] ok");
        assert_eq!(redact(r#"{"token":"abc","a":1}"#), r#"{"token":"[REDACTED]","a":1}"#);
        assert_eq!(redact("PASSWORD=secret"), "PASSWORD=[REDACTED]");
    }

    #[::core::prelude::v1::test]
    fn masks_long_hex_and_base64() {
        let hex = "0123456789abcdef0123456789abcdef";
        assert_eq!(redact(&format!("key {hex}")), "key [REDACTED]");
        let base64 = "QUJDREVGR0hJSktMTU5PUFFSU1RVVldYWVo0MTIz+/=";
        assert_eq!(redact(base64), "[REDACTED]");
    }

    #[::core::prelude::v1::test]
    fn keeps_normal_lines() {
        let line = "mirai-mcp: listening on 127.0.0.1:10130 for the_very_long_identifier_without_any_digits_at_all";
        assert_eq!(redact(line), line);
        assert_eq!(redact("short sk-1 and token only"), "short sk-1 and token only");
    }

    #[::core::prelude::v1::test]
    fn handles_non_ascii_text() {
        assert_eq!(redact("héllo token=abc wörld"), "héllo token=[REDACTED] wörld");
    }
}
