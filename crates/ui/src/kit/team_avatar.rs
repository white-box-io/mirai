//! Agent team faces: the member's soft OKLCH circle, a 1.5 px ring, and a Notionists face on top
//! (`team_avatars`, 48 faces built into the app, each decoded once). Also the overlapping stack of faces.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;

/// A member's colours for the current theme (the design's dark and light OKLCH values).
pub struct MemberColors {
    pub circle: Hsla,
    pub ring: Hsla,
    pub name: Hsla,
}

fn hsla(rgb: [f32; 3]) -> Hsla {
    Rgba { r: rgb[0], g: rgb[1], b: rgb[2], a: 1.0 }.into()
}

pub fn member_colors(hue: f32, cx: &App) -> MemberColors {
    let (circle, ring, name) = if cx.theme().mode.is_dark() { team::avatar_colors(hue) } else { team::avatar_colors_light(hue) };
    MemberColors { circle: hsla(circle), ring: hsla(ring), name: hsla(name) }
}

fn face_image(name: &str) -> Arc<Image> {
    static CACHE: OnceLock<Mutex<HashMap<usize, Arc<Image>>>> = OnceLock::new();
    let index = team_avatars::face_index(name);
    let mut cache = CACHE.get_or_init(Default::default).lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    cache.entry(index).or_insert_with(|| Arc::new(Image::from_bytes(ImageFormat::Svg, team_avatars::face_svg(name).to_vec()))).clone()
}

/// One face, `size` across.
pub fn team_avatar(name: &str, hue: f32, size: Pixels, cx: &App) -> Div {
    let colors = member_colors(hue, cx);
    div().size(size).flex_none().rounded_full().bg(colors.circle).border(px(1.5)).border_color(colors.ring).overflow_hidden().child(img(face_image(name)).size(size))
}

/// Faces side by side, each `overlap` over the one before, with an `edge` ring in the page colour so they read apart.
pub fn team_avatar_stack(members: &[(String, f32)], size: Pixels, overlap: Pixels, edge: Hsla, cx: &App) -> Div {
    const SHOWN: usize = 6;
    let mut stack = div().flex().flex_row().items_center().flex_none();
    for (position, (name, hue)) in members.iter().take(SHOWN).enumerate() {
        let face = div().rounded_full().border_2().border_color(edge).child(team_avatar(name, *hue, size, cx));
        stack = stack.child(if position == 0 { face } else { face.ml(-overlap) });
    }
    stack
}
