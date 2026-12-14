//! Sizes of layers as drawn: text grows in height with its lines.

use crate::document::{Frame, Layer, LayerKind, TextLayer};

pub const MM_PER_PT: f32 = 25.4 / 72.0;
pub const LINE_HEIGHT: f32 = 1.2;

pub fn text_size_mm(text: &TextLayer) -> f32 {
    text.size_pt * MM_PER_PT
}

/// Rough width of one character, so lines wrap close to what the font draws.
fn char_width_mm(text: &TextLayer) -> f32 {
    let factor = match text.weight {
        crate::document::FontWeight::Bold => 0.58,
        _ => 0.52,
    };
    text_size_mm(text) * factor
}

/// The text broken into lines that fit the box width. A new line in the text always breaks.
pub fn text_lines(text: &TextLayer, width_mm: f32) -> Vec<String> {
    let per_line = ((width_mm / char_width_mm(text)).floor() as usize).max(1);
    let mut lines = Vec::new();
    for paragraph in text.text.split('\n') {
        let mut current = String::new();
        for word in paragraph.split_whitespace() {
            let needed = if current.is_empty() { word.chars().count() } else { current.chars().count() + 1 + word.chars().count() };
            if needed > per_line && !current.is_empty() {
                lines.push(std::mem::take(&mut current));
            }
            if !current.is_empty() {
                current.push(' ');
            }
            current.push_str(word);
        }
        lines.push(current);
    }
    lines
}

pub fn text_height_mm(text: &TextLayer, width_mm: f32) -> f32 {
    text_lines(text, width_mm).len() as f32 * text_size_mm(text) * LINE_HEIGHT
}

/// The frame a layer takes on the page.
pub fn layer_frame(layer: &Layer) -> Frame {
    match &layer.kind {
        LayerKind::Text(text) => Frame { height: text_height_mm(text, layer.frame.width), ..layer.frame },
        _ => layer.frame,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{FontWeight, TextAlign};

    fn sample(text: &str) -> TextLayer {
        TextLayer { text: text.into(), family: "Arial".into(), size_pt: 12.0, weight: FontWeight::Regular, align: TextAlign::Left, colour: "#000000".into() }
    }

    #[test]
    fn long_text_wraps_and_grows() {
        let text = sample("one two three four five six seven eight nine ten eleven twelve");
        assert!(text_lines(&text, 30.0).len() > 1);
        assert!(text_height_mm(&text, 30.0) > text_height_mm(&text, 300.0));
    }

    #[test]
    fn explicit_new_lines_break() {
        assert_eq!(text_lines(&sample("a\nb\nc"), 200.0), vec!["a", "b", "c"]);
    }
}
