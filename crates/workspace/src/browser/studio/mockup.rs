//! Draws an iPhone around a page shot: titanium edge, black bezel, rounded screen, Dynamic Island,
//! side buttons and a soft shadow. All sizes follow the shot's width, so any scale works.

use image::{ImageBuffer, Rgba, RgbaImage};

/// Where the phone sits: a clear background (PNG shots) or a dark one (videos have no transparency).
#[derive(Clone, Copy)]
pub(crate) enum Backdrop {
    Clear,
    Dark,
}

pub(super) const DARK_BACKDROP: [f32; 3] = [15., 16., 19.];
const BODY: [f32; 3] = [10., 10., 11.];
const TITANIUM: [f32; 3] = [78., 80., 86.];
const BUTTON: [f32; 3] = [58., 60., 65.];

struct Layout {
    canvas_width: u32,
    canvas_height: u32,
    screen_left: f32,
    screen_top: f32,
    screen_width: f32,
    screen_height: f32,
    screen_radius: f32,
    bezel: f32,
    edge: f32,
}

fn layout(shot_width: u32, shot_height: u32) -> Layout {
    let width = shot_width as f32;
    let bezel = (width * 0.045).round();
    let padding = (width * 0.14).round();
    let even = |size: f32| (size as u32 + 1) & !1;
    Layout {
        canvas_width: even(width + 2. * (bezel + padding)),
        canvas_height: even(shot_height as f32 + 2. * (bezel + padding)),
        screen_left: bezel + padding,
        screen_top: bezel + padding,
        screen_width: width,
        screen_height: shot_height as f32,
        screen_radius: width * 0.14,
        bezel,
        edge: (width * 0.008).max(1.5),
    }
}

/// Signed distance from a point to a rounded rectangle (negative inside).
fn rounded_rect_distance(x: f32, y: f32, left: f32, top: f32, width: f32, height: f32, radius: f32) -> f32 {
    let half_width = width / 2.;
    let half_height = height / 2.;
    let offset_x = (x - (left + half_width)).abs() - (half_width - radius);
    let offset_y = (y - (top + half_height)).abs() - (half_height - radius);
    let outside = (offset_x.max(0.).powi(2) + offset_y.max(0.).powi(2)).sqrt();
    outside + offset_x.max(offset_y).min(0.) - radius
}

/// How much of a pixel a shape covers, from its distance (smooth edge, one pixel wide).
fn coverage(distance: f32) -> f32 {
    (0.5 - distance).clamp(0., 1.)
}

pub(super) fn blend(under: [f32; 4], color: [f32; 3], alpha: f32) -> [f32; 4] {
    let out_alpha = alpha + under[3] * (1. - alpha);
    if out_alpha <= 0. {
        return [0.; 4];
    }
    let mix = |channel: usize| (color[channel] * alpha + under[channel] * under[3] * (1. - alpha)) / out_alpha;
    [mix(0), mix(1), mix(2), out_alpha]
}

/// Side buttons as (left, top, width, height), in canvas pixels.
fn buttons(layout: &Layout) -> Vec<(f32, f32, f32, f32)> {
    let body_left = layout.screen_left - layout.bezel;
    let body_right = layout.screen_left + layout.screen_width + layout.bezel;
    let thickness = layout.bezel * 0.35;
    let top = layout.screen_top;
    let unit = layout.screen_width;
    vec![
        (body_left - thickness, top + unit * 0.30, thickness + 2., unit * 0.07),
        (body_left - thickness, top + unit * 0.45, thickness + 2., unit * 0.14),
        (body_left - thickness, top + unit * 0.63, thickness + 2., unit * 0.14),
        (body_right - 2., top + unit * 0.50, thickness + 2., unit * 0.22),
    ]
}

fn shot_pixel(shot: &RgbaImage, x: f32, y: f32) -> [f32; 3] {
    let column = (x.max(0.) as u32).min(shot.width() - 1);
    let row = (y.max(0.) as u32).min(shot.height() - 1);
    let Rgba([red, green, blue, _]) = *shot.get_pixel(column, row);
    [red as f32, green as f32, blue as f32]
}

/// The phone with the shot on its screen.
pub(crate) fn frame(shot: &RgbaImage, backdrop: Backdrop) -> RgbaImage {
    let layout = layout(shot.width(), shot.height());
    let body_left = layout.screen_left - layout.bezel;
    let body_top = layout.screen_top - layout.bezel;
    let body_width = layout.screen_width + 2. * layout.bezel;
    let body_height = layout.screen_height + 2. * layout.bezel;
    let body_radius = layout.screen_radius + layout.bezel;
    let island_width = layout.screen_width * 0.3;
    let island_height = layout.screen_width * 0.085;
    let island_left = layout.screen_left + (layout.screen_width - island_width) / 2.;
    let island_top = layout.screen_top + layout.screen_width * 0.028;
    let shadow_blur = layout.screen_width * 0.07;
    let shadow_drop = layout.screen_width * 0.03;
    let side_buttons = buttons(&layout);

    ImageBuffer::from_fn(layout.canvas_width, layout.canvas_height, |column, row| {
        let x = column as f32 + 0.5;
        let y = row as f32 + 0.5;
        let mut pixel = match backdrop {
            Backdrop::Clear => [0.; 4],
            Backdrop::Dark => [DARK_BACKDROP[0], DARK_BACKDROP[1], DARK_BACKDROP[2], 1.],
        };
        let shadow_distance = rounded_rect_distance(x, y - shadow_drop, body_left, body_top, body_width, body_height, body_radius);
        let shadow = 0.5 * (1. - (shadow_distance / shadow_blur).clamp(0., 1.)).powi(2);
        pixel = blend(pixel, [0., 0., 0.], shadow);
        for &(left, top, width, height) in &side_buttons {
            let distance = rounded_rect_distance(x, y, left, top, width, height, width * 0.45);
            pixel = blend(pixel, BUTTON, coverage(distance));
        }
        let body_distance = rounded_rect_distance(x, y, body_left, body_top, body_width, body_height, body_radius);
        let body_cover = coverage(body_distance);
        if body_cover > 0. {
            let edge_mix = coverage(body_distance + layout.edge);
            let body_color = [0, 1, 2].map(|channel| TITANIUM[channel] * (1. - edge_mix) + BODY[channel] * edge_mix);
            pixel = blend(pixel, body_color, body_cover);
            let screen_distance = rounded_rect_distance(x, y, layout.screen_left, layout.screen_top, layout.screen_width, layout.screen_height, layout.screen_radius);
            let screen_cover = coverage(screen_distance);
            if screen_cover > 0. {
                pixel = blend(pixel, shot_pixel(shot, x - layout.screen_left, y - layout.screen_top), screen_cover);
            }
            let island_distance = rounded_rect_distance(x, y, island_left, island_top, island_width, island_height, island_height / 2.);
            pixel = blend(pixel, [0., 0., 0.], coverage(island_distance));
        }
        Rgba([pixel[0].round() as u8, pixel[1].round() as u8, pixel[2].round() as u8, (pixel[3] * 255.).round() as u8])
    })
}

/// How the phone is drawn: straight on, or turned a little with a glass shine and a ground shadow.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Style {
    Flat,
    Tilt3d,
}

/// The `mockup` tool argument: true or "iphone" is flat, "iphone3d" is tilted, false or "" is no frame.
pub(crate) fn parse_style(name: &str) -> Result<Option<Style>, String> {
    match name.to_lowercase().as_str() {
        "" | "false" | "none" | "off" => Ok(None),
        "true" | "iphone" => Ok(Some(Style::Flat)),
        "iphone3d" => Ok(Some(Style::Tilt3d)),
        other => Err(format!("unknown mockup {other}: use true, iphone or iphone3d")),
    }
}

/// PNG or JPEG bytes in, framed PNG bytes out.
pub(crate) fn frame_png(shot_bytes: &[u8], backdrop: Backdrop, style: Style) -> Result<Vec<u8>, String> {
    let shot = image::load_from_memory(shot_bytes).map_err(|error| error.to_string())?.to_rgba8();
    let framed = match style {
        Style::Flat => frame(&shot, backdrop),
        Style::Tilt3d => super::mockup_3d::frame(&shot, backdrop),
    };
    let mut bytes = Vec::new();
    framed.write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png).map_err(|error| error.to_string())?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_is_bigger_and_even_with_the_shot_in_the_middle() {
        let shot = ImageBuffer::from_pixel(393, 852, Rgba([255, 0, 0, 255]));
        let framed = frame(&shot, Backdrop::Clear);
        assert!(framed.width() > 393 && framed.height() > 852);
        assert_eq!(framed.width() % 2, 0);
        assert_eq!(framed.height() % 2, 0);
        let middle = framed.get_pixel(framed.width() / 2, framed.height() / 2);
        assert_eq!(middle.0, [255, 0, 0, 255]);
        assert_eq!(framed.get_pixel(0, 0).0[3], 0);
    }
}
