//! A dithered classical scene behind the chat, tinted from the active theme at render time.
//!
//! The pictures are stored as 800x450 on/off dot grids (assets/backdrop, made by a dither script from the
//! free images below, one grid per light and dark theme). Nothing is baked in colour: the grid is turned into
//! an image tinted from the theme (primary fading to muted foreground) and cached until the picture, theme
//! colours or blur level change. The empty page draws it sharp; a started thread draws a box-blurred
//! copy at lower opacity (the glass effect), the blur level coming from Settings → Appearance.
//!
//! Sources, all CC0 on Wikimedia Commons (resized to 2400 px wide before dithering):
//! - parthenon: https://commons.wikimedia.org/wiki/File:Restoration_Parthenon_Acropolis_Athens.jpg (CC0)
//! - hephaestus: https://commons.wikimedia.org/wiki/File:Temple_of_Hephaestus_from_ancient_agora_Athens.jpg (CC0)
//! - colosseum: https://commons.wikimedia.org/wiki/File:Arches_of_the_Colosseum_against_a_blue_sky,_Rome.jpg (CC0)

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;
use image::{Frame, RgbaImage};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

const PICTURES: [(&[u8], &[u8]); 3] = [
    (include_bytes!("../../../assets/backdrop/parthenon-dark.png"), include_bytes!("../../../assets/backdrop/parthenon-light.png")),
    (include_bytes!("../../../assets/backdrop/hephaestus-dark.png"), include_bytes!("../../../assets/backdrop/hephaestus-light.png")),
    (include_bytes!("../../../assets/backdrop/colosseum-dark.png"), include_bytes!("../../../assets/backdrop/colosseum-light.png")),
];
const GRID_WIDTH: usize = 800;
const GRID_HEIGHT: usize = 450;
const EMPTY_OPACITY: f32 = 0.85;
const THREAD_OPACITY: f32 = 0.4;
const BLUR_LEVELS: u32 = 6;
const BLUR_CELLS_PER_LEVEL: usize = 2;
const BLUR_GAIN: f32 = 1.5;
pub const DEFAULT_BLUR_PERCENT: u8 = 50;
/// Sharp and blurred copies of the pictures lately shown, least recently used first.
const CACHE_SLOTS: usize = 16;

static PICTURE_COUNTER: AtomicUsize = AtomicUsize::new(0);
static CACHE: Mutex<Vec<(CacheKey, Arc<RenderImage>)>> = Mutex::new(Vec::new());
static PENDING: Mutex<Vec<CacheKey>> = Mutex::new(Vec::new());

#[derive(Clone, PartialEq, Eq, Hash)]
struct CacheKey {
    picture: usize,
    dark: bool,
    width: u32,
    height: u32,
    blur_level: u32,
    primary: [u32; 3],
    muted: [u32; 3],
}

/// The backdrop switches and blur level, read from preferences once per frame.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct BackdropSettings {
    pub empty_enabled: bool,
    pub thread_enabled: bool,
    pub blur_level: u32,
}

impl BackdropSettings {
    pub fn load() -> Self {
        let preferences = agent::store::load_preferences();
        Self {
            empty_enabled: !preferences.hide_empty_chat_backdrop,
            thread_enabled: !preferences.hide_thread_backdrop,
            blur_level: blur_level_for(preferences.backdrop_blur_percent.unwrap_or(DEFAULT_BLUR_PERCENT).min(100)),
        }
    }
}

fn blur_level_for(percent: u8) -> u32 {
    ((percent as u32 * BLUR_LEVELS + 50) / 100).max(1)
}

pub fn enabled() -> bool {
    !agent::store::load_preferences().hide_empty_chat_backdrop
}

pub fn thread_enabled() -> bool {
    !agent::store::load_preferences().hide_thread_backdrop
}

pub fn blur_percent() -> u8 {
    agent::store::load_preferences().backdrop_blur_percent.unwrap_or(DEFAULT_BLUR_PERCENT).min(100)
}

/// Call when a new thread starts: the next empty page shows the next picture.
pub fn next_picture() {
    PICTURE_COUNTER.fetch_add(1, Ordering::Relaxed);
}

/// Fills its parent (which must be `relative`); draw it before the landing content.
pub fn empty_chat_backdrop(cx: &App) -> AnyElement {
    let settings = BackdropSettings::load();
    if !settings.empty_enabled {
        return div().into_any_element();
    }
    empty_chat_backdrop_with(settings, cx)
}

/// The empty page's backdrop using settings already read for this frame.
pub fn empty_chat_backdrop_with(settings: BackdropSettings, cx: &App) -> AnyElement {
    if !settings.empty_enabled {
        return div().into_any_element();
    }
    let picture = PICTURE_COUNTER.load(Ordering::Relaxed) % PICTURES.len();
    backdrop_element(picture, 0, EMPTY_OPACITY, cx)
}

/// Sharp, full-strength copy for a header band (drawers), anchored to the bottom so the buildings show,
/// not the sky. Light mode is not faded like the chat page, since only a title sits on it.
pub fn band_backdrop(band_width: f32, cx: &App) -> AnyElement {
    let picture = PICTURE_COUNTER.load(Ordering::Relaxed) % PICTURES.len();
    let opacity = if cx.theme().mode.is_dark() { 1.0 } else { 0.9 };
    let Some(image) = tinted_image(picture, 0, cx) else {
        return div().absolute().top_0().left_0().size_full().into_any_element();
    };
    let picture_height = band_width * GRID_HEIGHT as f32 / GRID_WIDTH as f32;
    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .overflow_hidden()
        .child(img(image).absolute().left_0().bottom(px(-picture_height * 0.08)).w(px(band_width)).h(px(picture_height)).opacity(opacity))
        .into_any_element()
}

/// Blurred copy for a started thread. The picture follows the thread id, so it stays the same for that thread.
pub fn thread_backdrop(thread_id: &str, cx: &App) -> Option<AnyElement> {
    let settings = BackdropSettings::load();
    thread_backdrop_with(settings, thread_id, cx)
}

/// The thread backdrop using settings already read for this frame.
pub fn thread_backdrop_with(settings: BackdropSettings, thread_id: &str, cx: &App) -> Option<AnyElement> {
    if !settings.thread_enabled {
        return None;
    }
    let picture = thread_id.bytes().fold(0usize, |sum, byte| sum.wrapping_mul(31).wrapping_add(byte as usize)) % PICTURES.len();
    Some(backdrop_element(picture, settings.blur_level, THREAD_OPACITY, cx))
}

/// On a light background the coloured art fights with dark text, so it is drawn much fainter there.
const LIGHT_MODE_STRENGTH: f32 = 0.4;

fn backdrop_element(picture: usize, blur_level: u32, opacity: f32, cx: &App) -> AnyElement {
    let opacity = if cx.theme().mode.is_dark() { opacity } else { opacity * LIGHT_MODE_STRENGTH };
    let Some(image) = tinted_image(picture, blur_level, cx) else {
        return div().absolute().top_0().left_0().size_full().into_any_element();
    };
    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .overflow_hidden()
        .child(img(image).size_full().object_fit(ObjectFit::Cover).opacity(opacity))
        .into_any_element()
}

fn image_size(blur_level: u32) -> (u32, u32) {
    if blur_level == 0 {
        ((GRID_WIDTH * 2) as u32, (GRID_HEIGHT * 2) as u32)
    } else {
        (GRID_WIDTH as u32, GRID_HEIGHT as u32)
    }
}

fn tinted_image(picture: usize, blur_level: u32, cx: &App) -> Option<Arc<RenderImage>> {
    let theme = cx.theme();
    let dark = theme.mode.is_dark();
    let primary = Rgba::from(theme.primary);
    let muted = Rgba::from(theme.muted_foreground);
    let (width, height) = image_size(blur_level);
    let key = CacheKey {
        picture,
        dark,
        width,
        height,
        blur_level,
        primary: [primary.r.to_bits(), primary.g.to_bits(), primary.b.to_bits()],
        muted: [muted.r.to_bits(), muted.g.to_bits(), muted.b.to_bits()],
    };
    let mut cache = CACHE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(image) = lru_get(&mut cache, &key) {
        return Some(image);
    }
    let previous = cache.last().map(|(_, image)| image.clone());
    let start_build = {
        let mut pending = PENDING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if pending.contains(&key) {
            false
        } else {
            pending.push(key.clone());
            true
        }
    };
    drop(cache);
    if start_build {
        let build_key = key.clone();
        cx.spawn(async move |cx| {
            let image = cx.background_executor().spawn(async move { build_image(&build_key, primary, muted) }).await;
            let image = Arc::new(image);
            let _ = cx.update(|cx| {
                {
                    let mut pending = PENDING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                    if let Some(position) = pending.iter().position(|pending_key| *pending_key == key) {
                        pending.remove(position);
                    }
                }
                let mut cache = CACHE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                lru_insert(&mut cache, key, image);
                cx.refresh_windows();
            });
        })
        .detach();
    }
    previous
}

fn lru_get(cache: &mut Vec<(CacheKey, Arc<RenderImage>)>, key: &CacheKey) -> Option<Arc<RenderImage>> {
    let position = cache.iter().position(|(cached_key, _)| cached_key == key)?;
    let entry = cache.remove(position);
    let image = entry.1.clone();
    cache.push(entry);
    Some(image)
}

fn lru_insert(cache: &mut Vec<(CacheKey, Arc<RenderImage>)>, key: CacheKey, image: Arc<RenderImage>) {
    if let Some(position) = cache.iter().position(|(cached_key, _)| *cached_key == key) {
        cache.remove(position);
    }
    if cache.len() >= CACHE_SLOTS {
        cache.remove(0);
    }
    cache.push((key, image));
}

fn build_image(key: &CacheKey, primary: Rgba, muted: Rgba) -> RenderImage {
    let bytes = if key.dark { PICTURES[key.picture].0 } else { PICTURES[key.picture].1 };
    let grid = image::load_from_memory(bytes).map(|decoded| decoded.to_luma8().into_raw()).unwrap_or_else(|_| vec![0; GRID_WIDTH * GRID_HEIGHT]);
    let sharp = key.blur_level == 0;
    let intensity: Vec<u8> = if sharp {
        grid
    } else {
        let radius = key.blur_level as usize * BLUR_CELLS_PER_LEVEL;
        box_blur(&box_blur(&grid, radius), radius).into_iter().map(|value| (value as f32 * BLUR_GAIN).min(255.0) as u8).collect()
    };
    let (width, height) = (key.width as usize, key.height as usize);
    let mut pixels = Vec::with_capacity(width * height * 4);
    for y in 0..height {
        let mix = y as f32 / height as f32;
        let colour = [lerp(primary.r, muted.r, mix), lerp(primary.g, muted.g, mix), lerp(primary.b, muted.b, mix)];
        for x in 0..width {
            let value = if sharp { intensity[(y / 2) * GRID_WIDTH + x / 2] } else { intensity[y * GRID_WIDTH + x] };
            let alpha = value as f32 / 255.0;
            pixels.extend_from_slice(&[(colour[2] * alpha * 255.0) as u8, (colour[1] * alpha * 255.0) as u8, (colour[0] * alpha * 255.0) as u8, value]);
        }
    }
    let buffer = RgbaImage::from_raw(width as u32, height as u32, pixels).unwrap_or_else(|| RgbaImage::new(1, 1));
    RenderImage::new(vec![Frame::new(buffer)])
}

fn lerp(from: f32, to: f32, amount: f32) -> f32 {
    from + (to - from) * amount
}

/// One separable box blur pass over the dot grid, using running sums.
fn box_blur(grid: &[u8], radius: usize) -> Vec<u8> {
    let horizontal = blur_lines(grid, GRID_WIDTH, GRID_HEIGHT, radius, true);
    blur_lines(&horizontal, GRID_WIDTH, GRID_HEIGHT, radius, false)
}

fn blur_lines(source: &[u8], width: usize, height: usize, radius: usize, along_rows: bool) -> Vec<u8> {
    let (lines, length) = if along_rows { (height, width) } else { (width, height) };
    let index = |line: usize, position: usize| if along_rows { line * width + position } else { position * width + line };
    let window = (radius * 2 + 1) as u32;
    let mut output = vec![0u8; source.len()];
    for line in 0..lines {
        let mut sum: u32 = 0;
        for offset in 0..=radius.min(length - 1) {
            sum += source[index(line, offset)] as u32;
        }
        for position in 0..length {
            output[index(line, position)] = (sum / window) as u8;
            if position + radius + 1 < length {
                sum += source[index(line, position + radius + 1)] as u32;
            }
            if position >= radius {
                sum -= source[index(line, position - radius)] as u32;
            }
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_key(index: usize) -> CacheKey {
        CacheKey { picture: 0, dark: false, width: index as u32, height: 1, blur_level: 0, primary: [0; 3], muted: [0; 3] }
    }

    fn test_image() -> Arc<RenderImage> {
        Arc::new(RenderImage::new(vec![Frame::new(RgbaImage::new(1, 1))]))
    }

    #[::core::prelude::v1::test]
    fn backdrop_cache_keeps_sixteen_recent_images() {
        assert!(CACHE_SLOTS >= 16);
        let mut cache = Vec::new();
        for index in 0..CACHE_SLOTS + 4 {
            lru_insert(&mut cache, test_key(index), test_image());
        }
        assert_eq!(cache.len(), CACHE_SLOTS);
        assert_eq!(cache.first().unwrap().0.width, 4);
        assert_eq!(cache.last().unwrap().0.width, (CACHE_SLOTS + 3) as u32);
        assert!(lru_get(&mut cache, &test_key(4)).is_some());
        assert_eq!(cache.last().unwrap().0.width, 4);
        lru_insert(&mut cache, test_key(CACHE_SLOTS + 4), test_image());
        assert_eq!(cache.len(), CACHE_SLOTS);
        assert_eq!(cache.first().unwrap().0.width, 6);
    }
}
