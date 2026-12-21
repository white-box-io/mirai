//! What one webview's request and message handlers answer: the host page's files, and the extension's local
//! resources (`asWebviewUri`), only from its local resource roots. From rscode's app/src/webview.rs (Apache-2.0).

use std::cell::RefCell;
use std::path::{Component, Path, PathBuf};

use futures::channel::mpsc::UnboundedSender;
use serde_json::Value;

use crate::uri::{Resource, fs_path, percent_decode};
use crate::{HOST_SITE, RESOURCE_AUTHORITY, WebviewEvent};

pub(crate) type Response = (u16, Vec<(&'static str, String)>, Vec<u8>);

pub(crate) struct Resources {
    pub id: String,
    /// src/vs/workbench/contrib/webview/browser/pre: the host page's files.
    pub pre_dir: PathBuf,
    pub roots: RefCell<Vec<Resource>>,
    pub events: UnboundedSender<WebviewEvent>,
}

impl Resources {
    /// A `{ channel, data }` text the bridge script posted.
    pub fn receive(&self, text: &str) {
        let Ok(Value::Object(mut message)) = serde_json::from_str(text) else { return };
        let channel = message.remove("channel").and_then(|channel| channel.as_str().map(str::to_string)).unwrap_or_default();
        let data = message.remove("data").unwrap_or(Value::Null);
        let _ = self.events.unbounded_send(WebviewEvent { id: self.id.clone(), channel, data });
    }

    /// The host page's files, and `file` resources under the roots. Other schemes (extension file systems) answer
    /// 404 for now.
    pub fn serve(&self, host: &str, path: &str, _query: &str, range: Option<String>, respond: impl FnOnce(Response) + 'static) {
        if is_subdomain(host, HOST_SITE) {
            let name = path.trim_start_matches('/');
            let inside = Path::new(name).components().all(|component| matches!(component, Component::Normal(_)));
            let file = self.pre_dir.join(name);
            respond(match inside.then(|| std::fs::read(&file)) {
                Some(Ok(bytes)) => (200, vec![("Content-Type", mime_type(&file).to_string())], bytes),
                _ => (404, Vec::new(), Vec::new()),
            });
            return;
        }
        let Some(resource) = resource_uri(host, path) else {
            respond((404, Vec::new(), Vec::new()));
            return;
        };
        if !is_contained(&resource, &self.roots.borrow()) {
            respond((401, Vec::new(), Vec::new()));
            return;
        }
        let bytes = (resource.scheme == "file").then(|| std::fs::read(fs_path(&resource.authority, &resource.path)).ok()).flatten();
        respond(resource_response(&resource.path, bytes, range.as_deref()));
    }
}

pub(crate) fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        206 => "Partial Content",
        401 => "Unauthorized",
        404 => "Not Found",
        _ => "Method Not Allowed",
    }
}

pub(crate) fn is_subdomain(host: &str, site: &str) -> bool {
    host.strip_suffix(site).is_some_and(|rest| rest.ends_with('.'))
}

/// The lowercase host and the percent-decoded path and query of an `https` URL.
pub(crate) fn https_url_parts(url: &str) -> Option<(String, String, String)> {
    let rest = url.strip_prefix("https://")?;
    let rest = rest.split_once('#').map_or(rest, |(rest, _)| rest);
    let (host, target) = rest.find(['/', '?']).map_or((rest, ""), |index| rest.split_at(index));
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let path = if path.is_empty() { "/" } else { path };
    Some((host.to_ascii_lowercase(), percent_decode(path), percent_decode(query)))
}

/// The resource an `asWebviewUri` URL names: `https://{scheme}+{authority}.vscode-resource.vscode-cdn.net{path}`.
pub fn resource_uri(host: &str, decoded_path: &str) -> Option<Resource> {
    let authority = host.strip_suffix(RESOURCE_AUTHORITY)?.strip_suffix('.')?;
    let (scheme, encoded_authority) = authority.split_once('+')?;
    Some(Resource { scheme: scheme.to_owned(), authority: decode_authority(encoded_authority), path: decoded_path.to_owned() })
}

/// webview.ts `decodeAuthority`: each `-` and four hex digits is the character of that code.
fn decode_authority(encoded: &str) -> String {
    let mut decoded = String::new();
    let mut rest = encoded;
    while let Some(index) = rest.find('-') {
        decoded.push_str(&rest[..index]);
        let digits = rest.get(index + 1..index + 5).filter(|digits| digits.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f')));
        match digits.and_then(|digits| char::from_u32(u32::from_str_radix(digits, 16).ok()?)) {
            Some(character) => {
                decoded.push(character);
                rest = &rest[index + 5..];
            }
            None => {
                decoded.push('-');
                rest = &rest[index + 1..];
            }
        }
    }
    decoded + rest
}

/// The resource, without `..` escapes, under a root of its scheme; compared ignoring case on Windows.
pub fn is_contained(resource: &Resource, roots: &[Resource]) -> bool {
    let separators: &[char] = &['/', '\\'];
    let path_of = |resource: &Resource| if resource.scheme == "file" { fs_path(&resource.authority, &resource.path).to_string_lossy().into_owned() } else { resource.path.clone() };
    let path = path_of(resource);
    if path.split(separators).any(|segment| segment == "..") {
        return false;
    }
    let comparable = |text: &str| if cfg!(windows) { text.to_lowercase().replace('\\', "/") } else { text.to_owned() };
    let path_text = comparable(&path);
    let under = |root: &Resource| {
        let root_text = comparable(&path_of(root));
        let root_text = root_text.trim_end_matches('/');
        path_text == root_text || path_text.strip_prefix(root_text).is_some_and(|rest| rest.starts_with('/'))
    };
    roots.iter().any(|root| root.scheme == resource.scheme && under(root))
}

/// platform/webview/common/mimeTypes.ts `getWebviewContentMimeType`, the common types.
pub fn mime_type(path: &Path) -> &'static str {
    let extension = path.extension().and_then(|extension| extension.to_str()).map(str::to_ascii_lowercase).unwrap_or_default();
    match extension.as_str() {
        "svg" => "image/svg+xml",
        "txt" => "text/plain",
        "css" => "text/css",
        "js" | "cjs" | "mjs" => "application/javascript",
        "json" | "map" => "application/json",
        "html" | "htm" => "text/html",
        "xml" => "application/xml",
        "wasm" => "application/wasm",
        "gif" => "image/gif",
        "ico" => "image/x-icon",
        "jpe" | "jpeg" | "jpg" => "image/jpg",
        "png" => "image/png",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "bmp" => "image/bmp",
        "mp3" => "audio/mpeg",
        "wav" => "audio/x-wav",
        "ogg" => "audio/ogg",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "pdf" => "application/pdf",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "woff" => "application/font-woff",
        "woff2" => "font/woff2",
        _ => "application/unknown",
    }
}

fn resource_response(path: &str, bytes: Option<Vec<u8>>, range: Option<&str>) -> Response {
    let Some(bytes) = bytes else { return (404, Vec::new(), Vec::new()) };
    let mut headers = vec![("Content-Type", mime_type(Path::new(path)).to_string()), ("Access-Control-Allow-Origin", "*".to_string()), ("Cache-Control", "no-cache".to_string())];
    let Some((start, end)) = range.and_then(|range| byte_range(range, bytes.len() as u64)) else {
        return (200, headers, bytes);
    };
    headers.push(("Content-Range", format!("bytes {start}-{end}/{}", bytes.len())));
    headers.push(("Accept-Ranges", "bytes".to_string()));
    (206, headers, bytes[start as usize..=end as usize].to_vec())
}

/// A `Range: bytes=start-end` header over `len` bytes, as the inclusive byte range to send.
pub fn byte_range(header: &str, len: u64) -> Option<(u64, u64)> {
    let (start, end) = header.strip_prefix("bytes=")?.split_once('-')?;
    let start: u64 = start.trim().parse().ok()?;
    let end = match end.trim() {
        "" => len.checked_sub(1)?,
        end => end.parse::<u64>().ok()?.min(len.checked_sub(1)?),
    };
    (start <= end).then_some((start, end))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resource_urls_decode() {
        let resource = resource_uri("file+.vscode-resource.vscode-cdn.net", "/c:/Users/me/ext/media/main.js").unwrap();
        assert_eq!(resource.scheme, "file");
        assert_eq!(resource.path, "/c:/Users/me/ext/media/main.js");
        assert_eq!(decode_authority("a-002eb"), "a.b");
    }

    #[test]
    fn only_resources_under_a_root_load() {
        let root = Resource { scheme: "file".into(), authority: String::new(), path: "/c:/ext".into() };
        let inside = Resource { scheme: "file".into(), authority: String::new(), path: "/C:/Ext/media/a.js".into() };
        let outside = Resource { scheme: "file".into(), authority: String::new(), path: "/c:/other/a.js".into() };
        let escape = Resource { scheme: "file".into(), authority: String::new(), path: "/c:/ext/../other/a.js".into() };
        assert_eq!(is_contained(&inside, std::slice::from_ref(&root)), cfg!(windows));
        assert!(!is_contained(&outside, std::slice::from_ref(&root)));
        assert!(!is_contained(&escape, &[root]));
    }

    #[test]
    fn ranges() {
        assert_eq!(byte_range("bytes=0-", 10), Some((0, 9)));
        assert_eq!(byte_range("bytes=2-4", 10), Some((2, 4)));
        assert_eq!(byte_range("bytes=5-2", 10), None);
    }
}
