//! The iPhone turned a little around its vertical axis: a shine on the glass, the flat phone warped with a
//! pinhole camera, and a soft shadow on the ground below it.

use image::{ImageBuffer, Rgba, RgbaImage};

use super::mockup::{self, Backdrop, DARK_BACKDROP, blend};

const TILT_DEGREES: f32 = 12.;
/// Camera distance in phone heights: bigger is flatter.
const CAMERA_DISTANCE: f32 = 3.;
/// The near side grows when turned, so the phone is drawn a bit smaller to stay inside the picture.
const ZOOM: f32 = 0.92;
const SHINE_STRENGTH: f32 = 0.16;

/// A pale diagonal streak and a faint top-left glow, as light on glass.
fn add_glass_shine(shot: &RgbaImage) -> RgbaImage {
    let (width, height) = (shot.width() as f32, shot.height() as f32);
    ImageBuffer::from_fn(shot.width(), shot.height(), |column, row| {
        let Rgba([red, green, blue, alpha]) = *shot.get_pixel(column, row);
        let across = column as f32 / width;
        let down = row as f32 / height;
        let diagonal = across * 0.75 + down * 0.45;
        let streak = (1. - ((diagonal - 0.42) / 0.09).powi(2)).max(0.) * SHINE_STRENGTH;
        let glow = (1. - diagonal * 1.6).max(0.) * SHINE_STRENGTH * 0.5;
        let shine = (streak + glow).min(0.4);
        let lift = |channel: u8| (channel as f32 + (255. - channel as f32) * shine).round() as u8;
        Rgba([lift(red), lift(green), lift(blue), alpha])
    })
}

/// Colour (0-255) and alpha (0-1) at a fractional position, blended between the four nearest pixels.
fn sample(image: &RgbaImage, x: f32, y: f32) -> Option<([f32; 3], f32)> {
    let (x, y) = (x - 0.5, y - 0.5);
    if x < -1. || y < -1. || x > image.width() as f32 || y > image.height() as f32 {
        return None;
    }
    let (left, top) = (x.floor(), y.floor());
    let (across, down) = (x - left, y - top);
    let mut color = [0f32; 3];
    let mut alpha = 0f32;
    for (corner_x, corner_y, weight) in [(0., 0., (1. - across) * (1. - down)), (1., 0., across * (1. - down)), (0., 1., (1. - across) * down), (1., 1., across * down)] {
        let column = (left + corner_x).clamp(0., image.width() as f32 - 1.) as u32;
        let row = (top + corner_y).clamp(0., image.height() as f32 - 1.) as u32;
        let Rgba([red, green, blue, pixel_alpha]) = *image.get_pixel(column, row);
        let covered = pixel_alpha as f32 / 255. * weight;
        color[0] += red as f32 * covered;
        color[1] += green as f32 * covered;
        color[2] += blue as f32 * covered;
        alpha += covered;
    }
    (alpha > 0.).then(|| ([color[0] / alpha, color[1] / alpha, color[2] / alpha], alpha))
}

/// Where the output pixel (relative to the middle, in flat-phone pixels) lands on the flat picture.
fn flat_position(offset_x: f32, offset_y: f32, camera: f32, (sin, cos): (f32, f32)) -> Option<(f32, f32)> {
    let depth_term = camera * cos - offset_x * sin;
    if depth_term <= 0. {
        return None;
    }
    let plane_x = offset_x * camera / depth_term;
    let distance = camera + plane_x * sin;
    Some((plane_x, offset_y * distance / camera))
}

/// A soft dark ellipse: 1 in the middle, 0 outside.
fn ground_shadow(x: f32, y: f32, middle_x: f32, middle_y: f32, radius_x: f32, radius_y: f32) -> f32 {
    let distance = ((x - middle_x) / radius_x).powi(2) + ((y - middle_y) / radius_y).powi(2);
    (-distance * 2.5).exp()
}

pub(super) fn frame(shot: &RgbaImage, backdrop: Backdrop) -> RgbaImage {
    let padding = (shot.width() as f32 * 0.14).round();
    let flat = mockup::frame(&add_glass_shine(shot), Backdrop::Clear);
    let (width, height) = (flat.width() as f32, flat.height() as f32);
    let angle = TILT_DEGREES.to_radians();
    let sin_cos = (angle.sin(), angle.cos());
    let camera = height * CAMERA_DISTANCE;
    let (middle_x, middle_y) = (width / 2., height / 2.);
    let body_bottom = middle_y + (height / 2. - padding) * ZOOM;
    let shadow_radius_x = (width / 2. - padding) * ZOOM * 0.95;
    let shadow_radius_y = width * 0.03;

    ImageBuffer::from_fn(flat.width(), flat.height(), |column, row| {
        let (x, y) = (column as f32 + 0.5, row as f32 + 0.5);
        let mut pixel = match backdrop {
            Backdrop::Clear => [0.; 4],
            Backdrop::Dark => [DARK_BACKDROP[0], DARK_BACKDROP[1], DARK_BACKDROP[2], 1.],
        };
        let shadow = ground_shadow(x, y, middle_x, body_bottom + shadow_radius_y * 0.6, shadow_radius_x, shadow_radius_y);
        pixel = blend(pixel, [0., 0., 0.], shadow * 0.6);
        let position = flat_position((x - middle_x) / ZOOM, (y - middle_y) / ZOOM, camera, sin_cos);
        if let Some((color, alpha)) = position.and_then(|(flat_x, flat_y)| sample(&flat, flat_x + middle_x, flat_y + middle_y)) {
            pixel = blend(pixel, color, alpha);
        }
        Rgba([pixel[0].round() as u8, pixel[1].round() as u8, pixel[2].round() as u8, (pixel[3] * 255.).round() as u8])
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tilted_phone_keeps_its_size_and_has_a_clear_corner() {
        let shot = ImageBuffer::from_pixel(393, 852, Rgba([0, 120, 255, 255]));
        let tilted = frame(&shot, Backdrop::Clear);
        let flat = mockup::frame(&shot, Backdrop::Clear);
        assert_eq!((tilted.width(), tilted.height()), (flat.width(), flat.height()));
        assert_eq!(tilted.get_pixel(0, 0).0[3], 0);
        let middle = tilted.get_pixel(tilted.width() / 2, tilted.height() / 2);
        assert!(middle.0[3] > 200);
    }
}
