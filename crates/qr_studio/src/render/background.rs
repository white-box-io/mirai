//! The page background: colour or gradient, then an optional picture.

use crate::colour::safe_hex;
use crate::document::{Background, Frame};
use crate::render::image::image_element;
use crate::render::xml::number;

pub fn background_element(background: &Background, width: f32, height: f32, unique: &str) -> String {
    let first = safe_hex(&background.colour, "#FFFFFF");
    let mut svg = String::new();
    match &background.gradient_to {
        Some(second) => {
            let second = safe_hex(second, "#FFFFFF");
            svg.push_str(&format!(
                "<defs><linearGradient id=\"bg{unique}\" x1=\"0\" y1=\"0\" x2=\"0\" y2=\"1\"><stop offset=\"0\" stop-color=\"{first}\"/><stop offset=\"1\" stop-color=\"{second}\"/></linearGradient></defs><rect width=\"{}\" height=\"{}\" fill=\"url(#bg{unique})\"/>",
                number(width),
                number(height)
            ));
        }
        None => svg.push_str(&format!("<rect width=\"{}\" height=\"{}\" fill=\"{first}\"/>", number(width), number(height))),
    }
    if let Some(picture) = &background.image {
        svg.push_str(&image_element(&picture.path, Frame::new(0.0, 0.0, width, height), picture.fit, 1.0));
    }
    svg
}
