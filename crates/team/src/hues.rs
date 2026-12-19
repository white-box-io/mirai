//! Each member gets a soft OKLCH colour. Hues step by the golden angle so neighbours differ.

/// Your own hue in the room (green).
pub const YOU_HUE: f32 = 150.0;
const LEADER_HUE: f32 = 45.0;
const GOLDEN_ANGLE: f32 = 137.5;
/// Hues closer than this to yours are moved on, so no agent looks like you.
const MIN_DISTANCE_FROM_YOU: f32 = 25.0;

/// The hue of the member at `index` (0 = leader).
pub fn hue_for_member(index: usize) -> f32 {
    let hue = (LEADER_HUE + GOLDEN_ANGLE * index as f32).rem_euclid(360.0);
    if hue_distance(hue, YOU_HUE) < MIN_DISTANCE_FROM_YOU { (hue + 2.0 * MIN_DISTANCE_FROM_YOU).rem_euclid(360.0) } else { hue }
}

fn hue_distance(left: f32, right: f32) -> f32 {
    let distance = (left - right).abs().rem_euclid(360.0);
    distance.min(360.0 - distance)
}

/// (avatar background, ring, name text) as sRGB 0..1 for a hue, from the design:
/// background oklch(0.88 0.075 h), ring oklch(0.72 0.11 h), name oklch(0.82 0.10 h).
pub fn avatar_colors(hue: f32) -> ([f32; 3], [f32; 3], [f32; 3]) {
    (oklch_to_rgb(0.88, 0.075, hue), oklch_to_rgb(0.72, 0.11, hue), oklch_to_rgb(0.82, 0.10, hue))
}

/// Light theme: (avatar background, ring, name text). Darker names so they read on a white page:
/// background oklch(0.90 0.06 h), ring oklch(0.72 0.11 h), name oklch(0.50 0.12 h).
pub fn avatar_colors_light(hue: f32) -> ([f32; 3], [f32; 3], [f32; 3]) {
    (oklch_to_rgb(0.90, 0.06, hue), oklch_to_rgb(0.72, 0.11, hue), oklch_to_rgb(0.50, 0.12, hue))
}

/// OKLCH (lightness 0..1, chroma, hue degrees) to gamma-encoded sRGB, each channel clamped to 0..1.
pub fn oklch_to_rgb(lightness: f32, chroma: f32, hue_degrees: f32) -> [f32; 3] {
    let hue = hue_degrees.to_radians();
    let (a, b) = (chroma * hue.cos(), chroma * hue.sin());
    let l_ = lightness + 0.396_337_78 * a + 0.215_803_76 * b;
    let m_ = lightness - 0.105_561_346 * a - 0.063_854_17 * b;
    let s_ = lightness - 0.089_484_18 * a - 1.291_485_5 * b;
    let (l, m, s) = (l_ * l_ * l_, m_ * m_ * m_, s_ * s_ * s_);
    let linear = [
        4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s,
        -1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s,
        -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s,
    ];
    linear.map(|channel| gamma_encode(channel.clamp(0.0, 1.0)))
}

fn gamma_encode(linear: f32) -> f32 {
    if linear <= 0.003_130_8 { 12.92 * linear } else { 1.055 * linear.powf(1.0 / 2.4) - 0.055 }
}
