//! Cross-platform WebView host facade and per-window popup cover tracking.

#[cfg(windows)]
mod windows;

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Mutex, OnceLock};

use gpui_kit::{Bounds, Pixels, Window, WindowId};

static COVERS: OnceLock<Mutex<HashMap<WindowId, Vec<Bounds<Pixels>>>>> = OnceLock::new();

/// Updates popup/tooltip/dialog cover rectangles for `window_id` so WebView2 cuts holes under them.
/// Returns true if the cover list changed.
pub fn set_covers(window_id: WindowId, covers: Vec<Bounds<Pixels>>) -> bool {
    let lock = COVERS.get_or_init(|| Mutex::new(HashMap::new()));
    let Ok(mut guard) = lock.lock() else { return false };
    if guard.get(&window_id) == Some(&covers) {
        return false;
    }
    guard.insert(window_id, covers);
    true
}

pub fn covers_for(window_id: WindowId) -> Vec<Bounds<Pixels>> {
    COVERS
        .get()
        .and_then(|lock| lock.lock().ok())
        .and_then(|guard| guard.get(&window_id).cloned())
        .unwrap_or_default()
}

pub fn supported() -> bool {
    #[cfg(windows)]
    return windows::supported();
    #[cfg(not(windows))]
    false
}

pub struct MediaWebview {
    #[cfg(windows)]
    native: windows::Native,
}

impl MediaWebview {
    pub fn new_file_url(window: &Window, path: &Path) -> Self {
        let url = file_url(path);
        #[cfg(windows)]
        let native = windows::Native::new(window, url, None);
        #[cfg(not(windows))]
        let _ = (window, url);
        Self {
            #[cfg(windows)]
            native,
        }
    }

    pub fn new_video(window: &Window, path: &Path, bg_css: &str) -> Self {
        let folder = path.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| Path::new(".").to_path_buf());
        let file_name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let src = format!("./{}", encode_uri_component(&file_name));
        let html = video_player_html(&src, bg_css);
        #[cfg(windows)]
        let native = windows::Native::new(
            window,
            windows::VIDEO_PAGE_URL.to_string(),
            Some(windows::VirtualMapping { folder, player_html: html }),
        );
        #[cfg(not(windows))]
        let _ = (window, folder, html);
        Self {
            #[cfg(windows)]
            native,
        }
    }

    pub fn place(&self, window: &Window, bounds: Bounds<Pixels>) {
        #[cfg(windows)]
        {
            let covers = covers_for(window.window_handle().window_id());
            self.native.place(window, bounds, &covers);
        }
        #[cfg(not(windows))]
        let _ = (window, bounds);
    }

    pub fn hide(&self) {
        #[cfg(windows)]
        self.native.hide();
    }

    pub fn reload(&self) {
        #[cfg(windows)]
        self.native.reload();
    }
}

pub fn file_url(path: &Path) -> String {
    let raw = path.to_string_lossy().replace('\\', "/");
    let trimmed = raw.trim_start_matches('/');
    let encoded: String = trimmed.split('/').map(encode_uri_component).collect::<Vec<_>>().join("/");
    // Keep Windows drive colon (`C:`) unencoded in file:/// URLs.
    let fixed = if encoded.as_bytes().get(1..4) == Some(b"%3A") {
        format!("{}:{}", &encoded[..1], &encoded[4..])
    } else {
        encoded
    };
    format!("file:///{fixed}")
}

fn encode_uri_component(part: &str) -> String {
    let mut out = String::with_capacity(part.len());
    for byte in part.bytes() {
        let safe = byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~');
        if safe {
            out.push(byte as char);
        } else {
            use std::fmt::Write as _;
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

fn video_player_html(src: &str, bg_css: &str) -> String {
    format!(
        r#"<!doctype html>
<html>
<head>
<meta charset="utf-8">
<style>
  html, body {{
    margin: 0;
    padding: 0;
    width: 100%;
    height: 100%;
    background: {bg_css};
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
  }}
  video {{
    max-width: 100%;
    max-height: 100%;
    width: 100%;
    height: 100%;
    outline: none;
    background: #000;
  }}
</style>
</head>
<body>
  <video controls preload="metadata" src="{src}"></video>
</body>
</html>"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn encodes_windows_paths_to_file_urls() {
        assert_eq!(file_url(Path::new(r"C:\My Docs\a&b #1.pdf")), "file:///C:/My%20Docs/a%26b%20%231.pdf");
    }
}
