// Mirai's own code: the little of VS Code's `URI` the breakpoint model needs, for `file` URIs above all.
//! File URIs as `UriComponents` JSON, their text form and the path on disk.

use std::path::Path;

use serde_json::{Value, json};

/// `URI.fsPath` of `UriComponents`: on Windows `/c:/a/b` reads `c:\a\b`.
pub fn fs_path(uri: &Value) -> String {
    let path = uri["path"].as_str().unwrap_or_default();
    let drive = path.len() >= 3 && path.starts_with('/') && path.as_bytes()[1].is_ascii_alphabetic() && path.as_bytes()[2] == b':';
    if drive {
        let rest = &path[1..];
        let mut text = rest[..1].to_ascii_lowercase() + &rest[1..];
        if cfg!(windows) {
            text = text.replace('/', "\\");
        }
        return text;
    }
    if cfg!(windows) { path.replace('/', "\\") } else { path.to_owned() }
}

/// `URI.file(path)` as `UriComponents`.
pub fn file_uri(path: &Path) -> Value {
    let mut text = path.to_string_lossy().replace('\\', "/");
    if !text.starts_with('/') {
        text.insert(0, '/');
    }
    json!({ "$mid": 1, "scheme": "file", "authority": "", "path": text, "query": "", "fragment": "" })
}

/// The path of a `file://` URI string; None for another scheme.
pub fn file_path_of(uri: &str) -> Option<String> {
    let rest = uri.strip_prefix("file://")?;
    let path = rest.find('/').map_or("", |at| &rest[at..]);
    Some(fs_path(&json!({ "path": percent_decode(path) })))
}

/// `URI.toString()` of a scheme and path: `file:///a/b%20c.js`, `untitled:Untitled-1`.
pub fn uri_text(scheme: &str, path: &str) -> String {
    let mut text = if scheme == "file" { String::from("file://") } else { format!("{scheme}:") };
    let path = match path.as_bytes() {
        // `/C:/a` is written with the drive letter in lower case and its colon encoded.
        [b'/', letter, b':', ..] if letter.is_ascii_alphabetic() => format!("/{}%3A{}", (*letter as char).to_ascii_lowercase(), &path[3..]),
        _ => path.to_owned(),
    };
    for (index, byte) in path.bytes().enumerate() {
        let keep = byte.is_ascii_alphanumeric() || b"-._~/".contains(&byte) || (byte == b'%' && path[index..].starts_with("%3A"));
        if keep {
            text.push(byte as char);
        } else {
            text.push_str(&format!("%{byte:02X}"));
        }
    }
    text
}

pub fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match (bytes[index], text.get(index + 1..index + 3).and_then(|hex| u8::from_str_radix(hex, 16).ok())) {
            (b'%', Some(byte)) => {
                decoded.push(byte);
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

/// Bytes that differ between calls and processes, from the standard library's per-process hash keys, the clock
/// and a counter.
pub fn fill_random(bytes: &mut [u8]) {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    for (index, chunk) in bytes.chunks_mut(8).enumerate() {
        let mut hasher = RandomState::new().build_hasher();
        hasher.write_u64(COUNTER.fetch_add(1, Ordering::Relaxed));
        hasher.write_usize(index);
        hasher.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|time| time.as_nanos()).unwrap_or_default());
        let value = hasher.finish().to_le_bytes();
        chunk.copy_from_slice(&value[..chunk.len()]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_uris_round_trip() {
        let uri = file_uri(Path::new("/w/a b.js"));
        assert_eq!(uri["path"], "/w/a b.js");
        assert_eq!(uri_text("file", "/w/a b.js"), "file:///w/a%20b.js");
        assert_eq!(uri_text("file", "/C:/w/a.js"), "file:///c%3A/w/a.js");
        assert_eq!(file_path_of("file:///w/a%20b.js").as_deref(), Some(if cfg!(windows) { "\\w\\a b.js" } else { "/w/a b.js" }));
        assert_eq!(fs_path(&json!({ "path": "/C:/w/a.js" })), if cfg!(windows) { "c:\\w\\a.js" } else { "c:/w/a.js" });
        assert_eq!(file_path_of("untitled:Untitled-1"), None);
    }

    #[test]
    fn random_bytes_differ() {
        let (mut a, mut b) = ([0u8; 16], [0u8; 16]);
        fill_random(&mut a);
        fill_random(&mut b);
        assert_ne!(a, b);
    }
}
