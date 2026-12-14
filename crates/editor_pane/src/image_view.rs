//! Image preview in the editor: shows PNG, JPG, GIF, WebP, and other image formats.

use gpui_kit::component::{ActiveTheme as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::io::Read as _;
use std::path::Path;

/// How much of the file is read to find the dimensions (headers sit at the start).
const HEADER_BYTES: u64 = 1024 * 1024;

/// What the preview shows above the picture; read once when the file opens.
#[derive(Clone, Debug, PartialEq)]
pub struct ImageInfo {
    pub dimensions: Option<(u32, u32)>,
    pub size_kb: f64,
}

/// Check if a file is an image based on extension.
pub fn is_image(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| matches!(ext.to_lowercase().as_str(), "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "ico"))
        .unwrap_or(false)
}

/// Check if a file is an SVG (special case: can be viewed as image or text).
pub fn is_svg(path: &Path) -> bool {
    path.extension().and_then(|ext| ext.to_str()).map(|ext| ext.eq_ignore_ascii_case("svg")).unwrap_or(false)
}

/// Reads the file's size and dimensions. Slow disk work: call it off the UI thread.
pub fn read_info(path: &Path) -> Result<ImageInfo, String> {
    let file = std::fs::File::open(path).map_err(|error| error.to_string())?;
    let size = file.metadata().map_err(|error| error.to_string())?.len();
    let mut header = Vec::new();
    file.take(HEADER_BYTES).read_to_end(&mut header).map_err(|error| error.to_string())?;
    Ok(ImageInfo { dimensions: read_dimensions(&header), size_kb: size as f64 / 1024.0 })
}

/// Render an image preview in the editor area. `info` is None while it is still being read.
pub fn render_image(path: &Path, info: Option<&Result<ImageInfo, String>>, cx: &App) -> impl IntoElement {
    let path_str = path.to_string_lossy().to_string();
    let file_name = path.file_name().map(|name| name.to_string_lossy().to_string()).unwrap_or_else(|| "Image".to_string());
    if let Some(Err(error)) = info {
        return v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .gap_2()
            .child(div().text_sm().text_color(cx.theme().muted_foreground).child("Failed to load image"))
            .child(div().text_xs().text_color(cx.theme().muted_foreground).child(error.clone()));
    }
    let details = info.and_then(|info| info.as_ref().ok()).map(describe);
    v_flex()
        .gap_4()
        .p_8()
        .size_full()
        .child(
            v_flex()
                .gap_2()
                .child(h_flex().gap_2().items_center().child(div().text_sm().font_semibold().text_color(cx.theme().foreground).child(file_name)))
                .when_some(details, |this, details| this.child(div().text_xs().text_color(cx.theme().muted_foreground).child(details))),
        )
        .child(div().flex_shrink_0().max_w(px(1200.)).max_h(px(800.)).child(img(path_str).w_full().h_full().object_fit(gpui::ObjectFit::Contain)))
}

fn describe(info: &ImageInfo) -> String {
    match info.dimensions {
        Some((width, height)) => format!("{width}\u{d7}{height} \u{2022} {:.1} KB", info.size_kb),
        None => format!("{:.1} KB", info.size_kb),
    }
}

/// Width and height from the start of a PNG or JPEG file; None for other formats.
fn read_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() >= 24 && &bytes[0..8] == b"\x89PNG\r\n\x1a\n" {
        let width = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
        let height = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
        return Some((width, height));
    }
    if bytes.len() > 2 && bytes[0] == 0xFF && bytes[1] == 0xD8 {
        for index in 0..bytes.len().saturating_sub(9) {
            if bytes[index] == 0xFF && bytes[index + 1] == 0xC0 {
                let height = u16::from_be_bytes([bytes[index + 5], bytes[index + 6]]) as u32;
                let width = u16::from_be_bytes([bytes[index + 7], bytes[index + 8]]) as u32;
                return Some((width, height));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn png_header_gives_the_size() {
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        png.extend_from_slice(&640u32.to_be_bytes());
        png.extend_from_slice(&480u32.to_be_bytes());
        assert_eq!(read_dimensions(&png), Some((640, 480)));
    }

    #[::core::prelude::v1::test]
    fn unknown_formats_have_no_dimensions() {
        assert_eq!(read_dimensions(b"GIF89a....."), None);
        assert_eq!(describe(&ImageInfo { dimensions: None, size_kb: 2.0 }), "2.0 KB");
        assert_eq!(describe(&ImageInfo { dimensions: Some((3, 4)), size_kb: 1.5 }), "3\u{d7}4 \u{2022} 1.5 KB");
    }

    #[::core::prelude::v1::test]
    fn missing_file_is_an_error() {
        assert!(read_info(Path::new("Z:/no/such/image.png")).is_err());
    }
}
