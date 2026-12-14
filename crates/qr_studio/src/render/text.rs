//! A text layer as SVG text, one tspan per line.

use crate::bounds::{LINE_HEIGHT, text_lines, text_size_mm};
use crate::colour::safe_hex;
use crate::document::{Frame, TextAlign, TextLayer};
use crate::render::xml::{escape, number};

fn family_css(family: &str) -> String {
    let clean: String = family.chars().filter(|character| !matches!(character, '\'' | '"' | '<' | '>' | '&' | ';')).collect();
    format!("{}, sans-serif", escape(&format!("'{}'", clean.trim())))
}

pub fn text_element(text: &TextLayer, frame: Frame) -> String {
    let size = text_size_mm(text);
    let (anchor, x) = match text.align {
        TextAlign::Left => ("start", frame.x),
        TextAlign::Center => ("middle", frame.center_x()),
        TextAlign::Right => ("end", frame.x + frame.width),
    };
    let lines = text_lines(text, frame.width);
    let mut tspans = String::new();
    for (index, line) in lines.iter().enumerate() {
        let dy = if index == 0 { 0.0 } else { size * LINE_HEIGHT };
        tspans.push_str(&format!("<tspan x=\"{}\" dy=\"{}\">{}</tspan>", number(x), number(dy), escape(line)));
    }
    format!(
        "<text x=\"{}\" y=\"{}\" font-family=\"{}\" font-size=\"{}\" font-weight=\"{}\" fill=\"{}\" text-anchor=\"{anchor}\">{tspans}</text>",
        number(x),
        number(frame.y + size),
        family_css(&text.family),
        number(size),
        text.weight.css(),
        safe_hex(&text.colour, "#000000"),
    )
}
