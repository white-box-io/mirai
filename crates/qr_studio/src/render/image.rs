//! Pictures in the SVG: files become data URIs so the SVG stands alone.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;

use base64::Engine as _;

use crate::document::{Frame, ImageFit};
use crate::render::xml::number;

type Cache = Mutex<HashMap<String, (Option<SystemTime>, String)>>;

fn cache() -> &'static Cache {
    static CACHE: OnceLock<Cache> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn mime_of(path: &str) -> Option<&'static str> {
    let extension = path.rsplit('.').next()?.to_ascii_lowercase();
    match extension.as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "gif" => Some("image/gif"),
        "webp" => Some("image/webp"),
        _ => None,
    }
}

/// The file as a data URI, or None when it is missing or not a picture. Cached until the file changes.
pub fn data_uri(path: &str) -> Option<String> {
    let mime = mime_of(path)?;
    let modified = std::fs::metadata(path).ok()?.modified().ok();
    if let Some((cached_time, uri)) = cache().lock().ok()?.get(path) {
        if *cached_time == modified {
            return Some(uri.clone());
        }
    }
    let bytes = std::fs::read(path).ok()?;
    let uri = format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes));
    cache().lock().ok()?.insert(path.to_string(), (modified, uri.clone()));
    Some(uri)
}

fn aspect_of(fit: ImageFit) -> &'static str {
    match fit {
        ImageFit::Cover => "xMidYMid slice",
        ImageFit::Contain => "xMidYMid meet",
        ImageFit::Stretch => "none",
    }
}

/// An `<image>` filling the frame by the fit rule. Empty when the file cannot be read.
pub fn image_element(path: &str, frame: Frame, fit: ImageFit, opacity: f32) -> String {
    let Some(uri) = data_uri(path) else { return String::new() };
    format!(
        "<image x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" preserveAspectRatio=\"{}\" opacity=\"{}\" href=\"{uri}\"/>",
        number(frame.x),
        number(frame.y),
        number(frame.width),
        number(frame.height),
        aspect_of(fit),
        number(opacity.clamp(0.0, 1.0)),
    )
}
