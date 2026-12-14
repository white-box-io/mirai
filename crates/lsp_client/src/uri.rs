//! `file://` URIs and paths. Servers on Windows send `file:///c%3A/dir`; we use `C:\dir`.

use std::path::{Path, PathBuf};

pub fn path_to_uri(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    let encoded = percent_encode(&text);
    if encoded.starts_with('/') { format!("file://{encoded}") } else { format!("file:///{encoded}") }
}

pub fn uri_to_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let decoded = percent_decode(rest);
    match drive_path(&decoded) {
        Some(windows_path) => Some(PathBuf::from(windows_path)),
        None => Some(PathBuf::from(decoded)),
    }
}

/// The same file always gets the same path value, whatever spelling it arrived in.
pub fn normalize_path(path: &Path) -> PathBuf {
    uri_to_path(&path_to_uri(path)).unwrap_or_else(|| path.to_path_buf())
}

fn drive_path(decoded: &str) -> Option<String> {
    let without_slash = decoded.strip_prefix('/').unwrap_or(decoded);
    let mut chars = without_slash.chars();
    let letter = chars.next().filter(char::is_ascii_alphabetic)?;
    if chars.next() != Some(':') {
        return None;
    }
    let rest = &without_slash[2..];
    Some(format!("{}:{}", letter.to_ascii_uppercase(), rest.replace('/', "\\")))
}

fn percent_encode(text: &str) -> String {
    let mut encoded = String::new();
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' | b':' => encoded.push(byte as char),
            other => encoded.push_str(&format!("%{other:02X}")),
        }
    }
    encoded
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let hex = bytes.get(index + 1..index + 3).and_then(|pair| std::str::from_utf8(pair).ok()).and_then(|pair| u8::from_str_radix(pair, 16).ok());
        match (bytes[index], hex) {
            (b'%', Some(value)) => {
                decoded.push(value);
                index += 3;
            }
            (byte, _) => {
                decoded.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_path_round_trips() {
        let path = Path::new(r"C:\My Projects\mirai\main.rs");
        let uri = path_to_uri(path);
        assert_eq!(uri, "file:///C:/My%20Projects/mirai/main.rs");
        assert_eq!(uri_to_path(&uri).unwrap(), path);
    }

    #[test]
    fn server_style_uri_matches_our_spelling() {
        let from_server = uri_to_path("file:///c%3A/Users/a/lib.rs").unwrap();
        assert_eq!(from_server, normalize_path(Path::new("C:/Users/a/lib.rs")));
        assert_eq!(from_server, Path::new(r"C:\Users\a\lib.rs"));
    }

    #[test]
    fn other_schemes_are_not_paths() {
        assert!(uri_to_path("https://doc.rust-lang.org").is_none());
    }
}
