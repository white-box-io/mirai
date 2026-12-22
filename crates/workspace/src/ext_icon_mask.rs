//! Extension view container icons that are pictures (PNG, JPEG) drawn the way VS Code draws them: as a mask in the
//! theme colour. VS Code's activity bar uses the picture's transparency only (`-webkit-mask`), so Kilo Code's black
//! square with a cut-out glyph shows light in a dark theme. GPUI tints only SVGs, so the picture's alpha becomes a
//! small SVG of rectangles once, cached in `~/.mirai/cache/extension-icons/mask-<hash>.svg`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::hash::{Hash as _, Hasher as _};
use std::path::{Path, PathBuf};

/// The mask's size in pixels; icons draw at 14 to 20 px, so this keeps edges smooth at 2x scale.
const MASK_SIZE: u32 = 48;
/// Alpha steps kept, so neighbouring pixels merge into one rectangle.
const ALPHA_STEPS: u32 = 16;

thread_local! {
    static MASKS: RefCell<HashMap<PathBuf, Option<PathBuf>>> = RefCell::new(HashMap::new());
}

/// The SVG mask for the picture at `path`, made the first time. `None` when the picture has no transparency (it
/// would be a plain square) or cannot be read; then the picture draws as it is.
pub(crate) fn mask_for(path: &Path) -> Option<PathBuf> {
    if let Some(known) = MASKS.with(|masks| masks.borrow().get(path).cloned()) {
        return known;
    }
    let made = make_mask(path);
    MASKS.with(|masks| masks.borrow_mut().insert(path.to_path_buf(), made.clone()));
    made
}

fn cache_dir() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    Some(PathBuf::from(home).join(".mirai").join("cache").join("extension-icons"))
}

fn make_mask(path: &Path) -> Option<PathBuf> {
    let modified = std::fs::metadata(path).and_then(|meta| meta.modified()).ok();
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    path.hash(&mut hasher);
    modified.hash(&mut hasher);
    MASK_SIZE.hash(&mut hasher);
    let file = cache_dir()?.join(format!("mask-{:016x}.svg", hasher.finish()));
    if file.is_file() {
        return Some(file);
    }
    let bytes = std::fs::read(path).ok()?;
    let svg = mask_svg(&bytes)?;
    std::fs::create_dir_all(file.parent()?).ok()?;
    std::fs::write(&file, svg).ok()?;
    Some(file)
}

/// The picture's transparency as SVG rectangles (one per run of equal alpha in a row), or `None` when it has none.
pub(crate) fn mask_svg(bytes: &[u8]) -> Option<String> {
    let picture = image::load_from_memory(bytes).ok()?.to_rgba8();
    if picture.pixels().all(|pixel| pixel[3] == 255) {
        return None;
    }
    let small = image::imageops::resize(&picture, MASK_SIZE, MASK_SIZE, image::imageops::FilterType::Triangle);
    let mut svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {MASK_SIZE} {MASK_SIZE}" shape-rendering="crispEdges">"#);
    let step = 255 / (ALPHA_STEPS - 1);
    for y in 0..MASK_SIZE {
        let mut x = 0;
        while x < MASK_SIZE {
            let level = (u32::from(small.get_pixel(x, y)[3]) + step / 2) / step;
            let start = x;
            while x < MASK_SIZE && (u32::from(small.get_pixel(x, y)[3]) + step / 2) / step == level {
                x += 1;
            }
            if level == 0 {
                continue;
            }
            let opacity = (level as f32 / (ALPHA_STEPS - 1) as f32).min(1.);
            let _ = write!(svg, r#"<rect x="{start}" y="{y}" width="{}" height="1" fill="black""#, x - start);
            if opacity < 1. {
                let _ = write!(svg, r#" fill-opacity="{opacity:.2}""#);
            }
            svg.push_str("/>");
        }
    }
    svg.push_str("</svg>");
    Some(svg)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(pixels: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
        let picture = image::RgbaImage::from_fn(8, 8, |x, y| image::Rgba(pixels(x, y)));
        let mut bytes = Vec::new();
        picture.write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png).unwrap();
        bytes
    }

    #[test]
    fn opaque_pictures_keep_their_colours() {
        assert!(mask_svg(&png(|_, _| [0, 0, 0, 255])).is_none());
    }

    #[test]
    fn transparency_becomes_rectangles() {
        let svg = mask_svg(&png(|x, _| if x < 4 { [0, 0, 0, 255] } else { [255, 255, 255, 0] })).unwrap();
        assert!(svg.starts_with("<svg"));
        assert!(svg.contains(r#"<rect x="0""#));
        assert!(!svg.contains(r#"x="40""#), "the clear half draws nothing");
    }
}
