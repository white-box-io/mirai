//! Screenshot files of the Browser pane: a size cap (so agents never get a huge image) and cleanup of old files.

use std::io::Cursor;
use std::path::PathBuf;
use std::time::Duration;

/// The longest side of a saved screenshot, in pixels.
const MAX_SIDE: u32 = 2000;
const MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);
const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

pub(crate) fn screenshot_folder() -> PathBuf {
    std::env::temp_dir().join("mirai-browser")
}

/// Width and height from the PNG header, without decoding the picture.
fn png_size(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 24 || bytes[..8] != PNG_SIGNATURE {
        return None;
    }
    let width = u32::from_be_bytes(bytes[16..20].try_into().ok()?);
    let height = u32::from_be_bytes(bytes[20..24].try_into().ok()?);
    Some((width, height))
}

/// The size to scale to so the longest side is `MAX_SIDE`; None when it already fits.
fn capped_size(width: u32, height: u32) -> Option<(u32, u32)> {
    let longest = width.max(height);
    if longest <= MAX_SIDE {
        return None;
    }
    let scale = MAX_SIDE as f64 / longest as f64;
    let scaled = |side: u32| ((side as f64 * scale).round() as u32).max(1);
    Some((scaled(width), scaled(height)))
}

/// The same picture, scaled down when its longest side is over 2000 px.
pub(crate) fn cap_longest_side(png: Vec<u8>) -> Result<Vec<u8>, String> {
    let Some((new_width, new_height)) = png_size(&png).and_then(|(width, height)| capped_size(width, height)) else { return Ok(png) };
    let picture = image::load_from_memory(&png).map_err(|error| error.to_string())?;
    let smaller = picture.resize_exact(new_width, new_height, image::imageops::FilterType::Lanczos3);
    let mut bytes = Vec::new();
    smaller.write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png).map_err(|error| error.to_string())?;
    Ok(bytes)
}

/// Deletes screenshots older than a day. Runs once at start, on a background thread.
pub(crate) fn delete_old_screenshots() {
    let Ok(entries) = std::fs::read_dir(screenshot_folder()) else { return };
    for entry in entries.flatten() {
        let is_old = entry.metadata().and_then(|metadata| metadata.modified()).ok().and_then(|modified| modified.elapsed().ok()).is_some_and(|age| age > MAX_AGE);
        if is_old && entry.path().extension().is_some_and(|extension| extension == "png") {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn small_pictures_stay_and_big_ones_shrink_in_proportion() {
        assert_eq!(capped_size(1280, 720), None);
        assert_eq!(capped_size(2000, 2000), None);
        assert_eq!(capped_size(4000, 2000), Some((2000, 1000)));
        assert_eq!(capped_size(1000, 5000), Some((400, 2000)));
    }

    #[::core::prelude::v1::test]
    fn png_header_is_read_without_decoding() {
        let mut header = PNG_SIGNATURE.to_vec();
        header.extend_from_slice(&[0, 0, 0, 13, b'I', b'H', b'D', b'R', 0, 0, 0x0F, 0xA0, 0, 0, 0x07, 0xD0]);
        assert_eq!(png_size(&header), Some((4000, 2000)));
        assert_eq!(png_size(b"not a png"), None);
    }
}
