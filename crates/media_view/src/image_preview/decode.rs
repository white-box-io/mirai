//! Off-UI-thread image metadata reading, decoding, and downscaling into GPUI RenderImage.

use std::io::Read as _;
use std::path::Path;
use std::sync::Arc;

use gpui_kit::RenderImage;
use image::imageops::FilterType;
use image::{DynamicImage, GenericImageView as _, ImageFormat, ImageReader};

use crate::cache::{self, CachedAsset, FileStamp};

/// Raster dimensions above this side length are downscaled on load to keep GPU textures fast.
const MAX_DISPLAY_SIDE: u32 = 4096;
const SVG_HEADER_BYTES: u64 = 64 * 1024;

#[derive(Clone)]
pub struct LoadedImage {
    pub render: Option<Arc<RenderImage>>,
    pub dimensions: Option<(u32, u32)>,
    pub format_name: &'static str,
    pub size_bytes: u64,
    pub downscaled: bool,
}

pub fn load_image(path: &Path, is_svg: bool) -> Result<LoadedImage, String> {
    let stamp = FileStamp::read(path).map_err(|error| error.to_string())?;
    let size_bytes = stamp.size;

    if is_svg {
        let dimensions = read_svg_dimensions(path);
        return Ok(LoadedImage {
            render: None,
            dimensions,
            format_name: "SVG",
            size_bytes,
            downscaled: false,
        });
    }

    if let Some(CachedAsset::Image { render, dimensions, format_name, downscaled, .. }) = cache::get(&stamp) {
        return Ok(LoadedImage { render, dimensions, format_name, size_bytes, downscaled });
    }

    let format = detect_format(path);
    let format_name = format_label(path, format);

    // Keep GIF on GPUI's native path loader so animated GIFs continue to animate.
    if format == Some(ImageFormat::Gif) {
        let dimensions = image::image_dimensions(path).ok();
        cache::insert(
            stamp,
            CachedAsset::Image { render: None, dimensions, format_name, downscaled: false, bytes: 0 },
        );
        return Ok(LoadedImage { render: None, dimensions, format_name, size_bytes, downscaled: false });
    }

    let reader = ImageReader::open(path)
        .map_err(|error| error.to_string())?
        .with_guessed_format()
        .map_err(|error| error.to_string())?;
    let decoded = reader.decode().map_err(|error| error.to_string())?;
    let (orig_w, orig_h) = decoded.dimensions();
    let (display, downscaled) = maybe_downscale(decoded);
    let mut rgba = display.to_rgba8();
    rgba_to_bgra(&mut rgba);
    let byte_len = rgba.as_raw().len();
    let render = Arc::new(RenderImage::new(vec![image::Frame::new(rgba)]));

    cache::insert(
        stamp,
        CachedAsset::Image {
            render: Some(render.clone()),
            dimensions: Some((orig_w, orig_h)),
            format_name,
            downscaled,
            bytes: byte_len,
        },
    );

    Ok(LoadedImage {
        render: Some(render),
        dimensions: Some((orig_w, orig_h)),
        format_name,
        size_bytes,
        downscaled,
    })
}

fn maybe_downscale(image: DynamicImage) -> (DynamicImage, bool) {
    let (width, height) = image.dimensions();
    if width <= MAX_DISPLAY_SIDE && height <= MAX_DISPLAY_SIDE {
        return (image, false);
    }
    (image.resize(MAX_DISPLAY_SIDE, MAX_DISPLAY_SIDE, FilterType::Triangle), true)
}

fn rgba_to_bgra(pixels: &mut [u8]) {
    for pixel in pixels.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
}

fn detect_format(path: &Path) -> Option<ImageFormat> {
    ImageReader::open(path)
        .ok()
        .and_then(|reader| reader.with_guessed_format().ok())
        .and_then(|reader| reader.format())
        .or_else(|| ImageFormat::from_path(path).ok())
}

fn format_label(path: &Path, format: Option<ImageFormat>) -> &'static str {
    match format {
        Some(ImageFormat::Png) => "PNG",
        Some(ImageFormat::Jpeg) => "JPEG",
        Some(ImageFormat::Gif) => "GIF",
        Some(ImageFormat::WebP) => "WebP",
        Some(ImageFormat::Bmp) => "BMP",
        Some(ImageFormat::Ico) => "ICO",
        Some(ImageFormat::Avif) => "AVIF",
        Some(ImageFormat::Tiff) => "TIFF",
        Some(ImageFormat::Tga) => "TGA",
        Some(ImageFormat::Qoi) => "QOI",
        _ => match path.extension().and_then(|ext| ext.to_str()).map(|s| s.to_ascii_lowercase()).as_deref() {
            Some("png") => "PNG",
            Some("jpg" | "jpeg") => "JPEG",
            Some("gif") => "GIF",
            Some("webp") => "WebP",
            Some("avif") => "AVIF",
            _ => "Image",
        },
    }
}

/// Reads `width`/`height` or `viewBox` from the start of an SVG file for initial fit sizing.
pub fn read_svg_dimensions(path: &Path) -> Option<(u32, u32)> {
    let file = std::fs::File::open(path).ok()?;
    let mut header = String::new();
    file.take(SVG_HEADER_BYTES).read_to_string(&mut header).ok()?;
    parse_svg_dimensions(&header)
}

pub fn parse_svg_dimensions(text: &str) -> Option<(u32, u32)> {
    let start = text.find("<svg")?;
    let end = text[start..].find('>')? + start;
    let tag = &text[start..end];
    if let (Some(w), Some(h)) = (svg_num_attr(tag, "width"), svg_num_attr(tag, "height"))
        && w > 0.0
        && h > 0.0
    {
        return Some((w.round() as u32, h.round() as u32));
    }
    let view_box = svg_attr(tag, "viewBox")?;
    let nums: Vec<f32> = view_box.split(|ch: char| ch.is_whitespace() || ch == ',').filter(|s| !s.is_empty()).filter_map(|s| s.parse().ok()).collect();
    if nums.len() == 4 && nums[2] > 0.0 && nums[3] > 0.0 {
        Some((nums[2].round() as u32, nums[3].round() as u32))
    } else {
        None
    }
}

fn svg_attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    for quote in ['"', '\''] {
        let needle = format!("{name}={quote}");
        if let Some(pos) = tag.find(&needle) {
            let rest = &tag[pos + needle.len()..];
            if let Some(end) = rest.find(quote) {
                return Some(&rest[..end]);
            }
        }
    }
    None
}

fn svg_num_attr(tag: &str, name: &str) -> Option<f32> {
    let raw = svg_attr(tag, name)?.trim();
    let trimmed = raw.trim_end_matches("px");
    trimmed.parse::<f32>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn parses_svg_viewbox_and_pixel_dimensions() {
        assert_eq!(parse_svg_dimensions(r#"<svg viewBox="0 0 24 32">"#), Some((24, 32)));
        assert_eq!(parse_svg_dimensions(r#"<svg width="120px" height="80px">"#), Some((120, 80)));
        assert_eq!(parse_svg_dimensions(r#"<svg width="100%" viewBox="0 0 64 64">"#), Some((64, 64)));
    }

    #[::core::prelude::v1::test]
    fn downscales_only_images_over_max_side() {
        let small = DynamicImage::new_rgba8(100, 80);
        let (_, down_small) = maybe_downscale(small);
        assert!(!down_small);

        let huge = DynamicImage::new_rgba8(5000, 2500);
        let (resized, down_huge) = maybe_downscale(huge);
        assert!(down_huge);
        assert_eq!(resized.dimensions(), (4096, 2048));
    }

    #[::core::prelude::v1::test]
    fn loads_and_caches_real_png_file() {
        let dir = std::env::temp_dir();
        let path = dir.join("mirai_media_view_test.png");
        let img = DynamicImage::new_rgba8(32, 16);
        img.save(&path).expect("write test png");
        let loaded = load_image(&path, false).expect("load test png");
        assert_eq!(loaded.dimensions, Some((32, 16)));
        assert_eq!(loaded.format_name, "PNG");
        assert!(loaded.render.is_some());
        assert!(!loaded.downscaled);
        cache::invalidate_path(&path);
        let _ = std::fs::remove_file(&path);
    }
}
