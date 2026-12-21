//! The bits of VS Code's `URI` webviews need: a resource's scheme, authority and path, and its file path.

use std::path::{Path, PathBuf};

use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resource {
    pub scheme: String,
    pub authority: String,
    pub path: String,
}

impl Resource {
    /// A `UriComponents` JSON object (`{ scheme, authority, path }`), as extensions send them.
    pub fn from_components(value: &Value) -> Option<Resource> {
        let text = |key: &str| value.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();
        let scheme = text("scheme");
        (!scheme.is_empty()).then(|| Resource { scheme, authority: text("authority"), path: text("path") })
    }

    /// A folder on disk as a `file` resource.
    pub fn file(path: &Path) -> Resource {
        let mut text = path.to_string_lossy().replace('\\', "/");
        if !text.starts_with('/') {
            text.insert(0, '/');
        }
        Resource { scheme: "file".into(), authority: String::new(), path: text }
    }
}

/// uri.ts `uriToFsPath`: `/c:/x` is `c:\x`; an authority makes a UNC path.
pub fn fs_path(authority: &str, path: &str) -> PathBuf {
    let bytes = path.as_bytes();
    let drive_path = bytes.len() >= 3 && bytes[0] == b'/' && bytes[1].is_ascii_alphabetic() && bytes[2] == b':';
    let text = if !authority.is_empty() && path.len() > 1 {
        format!("//{authority}{path}")
    } else if drive_path {
        format!("{}{}", (bytes[1] as char).to_ascii_lowercase(), &path[2..])
    } else {
        path.to_owned()
    };
    if cfg!(windows) { PathBuf::from(text.replace('/', "\\")) } else { PathBuf::from(text) }
}

/// `%XX` sequences decoded; bad ones kept as they are.
pub fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%'
            && let Some(hex) = text.get(index + 1..index + 3)
            && let Ok(byte) = u8::from_str_radix(hex, 16)
        {
            out.push(byte);
            index += 3;
            continue;
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drive_paths() {
        let path = fs_path("", "/C:/Users/me");
        assert_eq!(path.to_string_lossy(), if cfg!(windows) { "c:\\Users\\me" } else { "c:/Users/me" });
        assert_eq!(percent_decode("a%20b%zz"), "a b%zz");
        assert_eq!(Resource::file(Path::new("C:\\ext")).path, "/C:/ext");
    }
}
