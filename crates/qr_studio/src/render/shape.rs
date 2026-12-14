//! Rectangles, lines and circles.

use crate::colour::safe_hex;
use crate::document::{Frame, ShapeKind, ShapeLayer};
use crate::render::xml::number;

fn fill_attribute(fill: &str) -> String {
    if fill.trim().is_empty() { "none".into() } else { safe_hex(fill, "none") }
}

fn stroke_attributes(shape: &ShapeLayer) -> String {
    if shape.stroke_width_mm <= 0.0 || shape.stroke.trim().is_empty() {
        return String::new();
    }
    format!(" stroke=\"{}\" stroke-width=\"{}\"", safe_hex(&shape.stroke, "#000000"), number(shape.stroke_width_mm))
}

pub fn shape_element(shape: &ShapeLayer, frame: Frame) -> String {
    let stroke = stroke_attributes(shape);
    match shape.kind {
        ShapeKind::Rectangle => format!(
            "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{}\" fill=\"{}\"{stroke}/>",
            number(frame.x),
            number(frame.y),
            number(frame.width),
            number(frame.height),
            number(shape.corner_radius_mm.max(0.0)),
            fill_attribute(&shape.fill),
        ),
        ShapeKind::Circle => format!(
            "<ellipse cx=\"{}\" cy=\"{}\" rx=\"{}\" ry=\"{}\" fill=\"{}\"{stroke}/>",
            number(frame.center_x()),
            number(frame.center_y()),
            number(frame.width / 2.0),
            number(frame.height / 2.0),
            fill_attribute(&shape.fill),
        ),
        ShapeKind::Line => {
            let colour = if shape.stroke.trim().is_empty() { safe_hex(&shape.fill, "#000000") } else { safe_hex(&shape.stroke, "#000000") };
            let width = if shape.stroke_width_mm > 0.0 { shape.stroke_width_mm } else { 0.5 };
            format!(
                "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"{colour}\" stroke-width=\"{}\" stroke-linecap=\"round\"/>",
                number(frame.x),
                number(frame.center_y()),
                number(frame.x + frame.width),
                number(frame.center_y()),
                number(width),
            )
        }
    }
}
