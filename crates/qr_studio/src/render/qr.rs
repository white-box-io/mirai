//! A QR layer as SVG: one path for all dark modules, in the chosen style, plus gradient and logo.

use std::fmt::Write as _;

use crate::colour::safe_hex;
use crate::document::{Frame, QrLayer, QrStyle};
use crate::qr_matrix::{QrMatrix, encode};
use crate::render::image::data_uri;
use crate::render::xml::number;

const QUIET_MODULES: usize = 2;

pub fn qr_element(layer: &QrLayer, data: &str, frame: Frame, unique: &str) -> String {
    let Ok(mut matrix) = encode(data, layer.logo.is_some()) else { return empty_placeholder(frame) };
    if let Some(logo) = &layer.logo {
        matrix.clear_centre(logo.scale);
    }
    let total = matrix.size + 2 * QUIET_MODULES;
    let side = frame.width.min(frame.height);
    let scale = side / total as f32;
    let mut svg = format!("<g transform=\"translate({} {}) scale({})\">", number(frame.x), number(frame.y), number(scale));
    let fill = write_fill(&mut svg, layer, total, unique);
    if let Some(background) = &layer.background {
        let _ = write!(svg, "<rect width=\"{total}\" height=\"{total}\" fill=\"{}\"/>", safe_hex(background, "#FFFFFF"));
    }
    let _ = write!(svg, "<path fill=\"{fill}\" d=\"{}\"/>", modules_path(&matrix, layer.style));
    if let Some(logo) = &layer.logo {
        svg.push_str(&logo_element(&matrix, logo.scale, &logo.path, layer.background.as_deref()));
    }
    svg.push_str("</g>");
    svg
}

fn empty_placeholder(frame: Frame) -> String {
    format!(
        "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"none\" stroke=\"#9CA3AF\" stroke-width=\"0.4\" stroke-dasharray=\"2 2\"/>",
        number(frame.x),
        number(frame.y),
        number(frame.width),
        number(frame.height)
    )
}

/// The fill value; a gradient is defined first when there is a second colour.
fn write_fill(svg: &mut String, layer: &QrLayer, total: usize, unique: &str) -> String {
    let first = safe_hex(&layer.colour, "#000000");
    let Some(second) = &layer.gradient_to else { return first };
    let second = safe_hex(second, "#000000");
    let _ = write!(
        svg,
        "<defs><linearGradient id=\"qg{unique}\" gradientUnits=\"userSpaceOnUse\" x1=\"0\" y1=\"0\" x2=\"{total}\" y2=\"{total}\"><stop offset=\"0\" stop-color=\"{first}\"/><stop offset=\"1\" stop-color=\"{second}\"/></linearGradient></defs>"
    );
    format!("url(#qg{unique})")
}

fn modules_path(matrix: &QrMatrix, style: QrStyle) -> String {
    let mut path = String::new();
    for row in 0..matrix.size {
        let y = row + QUIET_MODULES;
        match style {
            QrStyle::Square => square_runs(matrix, row, y, &mut path),
            QrStyle::Rounded => each_module(matrix, row, y, &mut path, rounded_module),
            QrStyle::Dots => each_module(matrix, row, y, &mut path, dot_module),
        }
    }
    path
}

fn square_runs(matrix: &QrMatrix, row: usize, y: usize, path: &mut String) {
    let mut column = 0;
    while column < matrix.size {
        if !matrix.is_dark(column, row) {
            column += 1;
            continue;
        }
        let start = column;
        while column < matrix.size && matrix.is_dark(column, row) {
            column += 1;
        }
        let _ = write!(path, "M{} {}h{}v1h-{}z", start + QUIET_MODULES, y, column - start, column - start);
    }
}

fn each_module(matrix: &QrMatrix, row: usize, y: usize, path: &mut String, draw: fn(usize, usize, &mut String)) {
    for column in 0..matrix.size {
        if matrix.is_dark(column, row) {
            draw(column + QUIET_MODULES, y, path);
        }
    }
}

fn rounded_module(x: usize, y: usize, path: &mut String) {
    let _ = write!(path, "M{} {}h.4a.3 .3 0 0 1 .3 .3v.4a.3 .3 0 0 1 -.3 .3h-.4a.3 .3 0 0 1 -.3 -.3v-.4a.3 .3 0 0 1 .3 -.3z", number(x as f32 + 0.3), y);
}

fn dot_module(x: usize, y: usize, path: &mut String) {
    let _ = write!(path, "M{} {}a.45 .45 0 1 0 .9 0a.45 .45 0 1 0 -.9 0z", number(x as f32 + 0.05), number(y as f32 + 0.5));
}

fn logo_element(matrix: &QrMatrix, scale: f32, path: &str, background: Option<&str>) -> String {
    let side = matrix.logo_side_modules(scale);
    let start = QUIET_MODULES + (matrix.size - side.min(matrix.size)) / 2;
    let mut svg = String::new();
    if let Some(background) = background {
        let _ = write!(svg, "<rect x=\"{start}\" y=\"{start}\" width=\"{side}\" height=\"{side}\" fill=\"{}\"/>", safe_hex(background, "#FFFFFF"));
    }
    if let Some(uri) = data_uri(path) {
        let inset = side as f32 * 0.08;
        let _ = write!(
            svg,
            "<image x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" preserveAspectRatio=\"xMidYMid meet\" href=\"{uri}\"/>",
            number(start as f32 + inset),
            number(start as f32 + inset),
            number(side as f32 - 2.0 * inset),
            number(side as f32 - 2.0 * inset),
        );
    }
    svg
}
