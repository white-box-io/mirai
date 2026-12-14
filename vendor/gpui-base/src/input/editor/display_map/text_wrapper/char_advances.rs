//! Fast exact widths for monospace text: cached per-character advances, summed.
//! Text that needs real shaping (complex scripts, combining marks, emoji) returns `None`.

use gpui::{Font, Pixels, WindowTextSystem, px};
use std::collections::HashMap;

/// Highest code point summed without shaping. Above this, scripts may combine or reorder.
const LAST_SIMPLE_CHAR: char = '\u{02FF}';

pub(super) struct CharAdvances {
    font: Option<(Font, Pixels)>,
    monospace: bool,
    ascii: [Option<Pixels>; 128],
    other: HashMap<char, Pixels>,
}

impl Default for CharAdvances {
    fn default() -> Self {
        Self {
            font: None,
            monospace: false,
            ascii: [None; 128],
            other: HashMap::new(),
        }
    }
}

impl CharAdvances {
    /// Keeps cached advances while the font and size stay the same.
    pub(super) fn use_font(&mut self, text_system: &WindowTextSystem, font: &Font, size: Pixels) {
        if self.font.as_ref() == Some(&(font.clone(), size)) {
            return;
        }
        *self = Self::default();
        self.font = Some((font.clone(), size));
        self.monospace = is_monospace(|ch| self.advance(text_system, ch));
    }

    /// Width with tabs widened to the next stop, or `None` when the text must be shaped.
    pub(super) fn width(
        &mut self,
        text_system: &WindowTextSystem,
        text: &str,
        tab_stop: Pixels,
    ) -> Option<Pixels> {
        let stop = f64::from(f32::from(tab_stop));
        let shaped_tabs = stop <= 0. && text.contains('\t');
        if !self.monospace || shaped_tabs || !is_simple_text(text) {
            return None;
        }
        let mut x = 0_f64;
        for ch in text.chars() {
            if ch == '\t' {
                x = stop * ((x / stop).floor() + 1.);
            } else {
                x += f64::from(f32::from(self.advance(text_system, ch)));
            }
        }
        Some(px(x as f32))
    }

    fn advance(&mut self, text_system: &WindowTextSystem, ch: char) -> Pixels {
        let (font, size) = self.font.clone().expect("font set before measuring");
        let measure = || text_system.layout_width(text_system.resolve_font(&font), size, ch);
        if ch.is_ascii() {
            let slot = &mut self.ascii[ch as usize];
            *slot.get_or_insert_with(measure)
        } else {
            *self.other.entry(ch).or_insert_with(measure)
        }
    }
}

fn is_monospace(mut advance: impl FnMut(char) -> Pixels) -> bool {
    let reference = advance('m');
    reference > px(0.) && ['i', 'W', '.', ' ', '0'].iter().all(|&ch| advance(ch) == reference)
}

/// Control characters other than tab, and anything past Latin and IPA, go to the shaper.
fn is_simple_text(text: &str) -> bool {
    text.chars()
        .all(|ch| ch == '\t' || (!ch.is_control() && ch <= LAST_SIMPLE_CHAR))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simple_text_excludes_complex_scripts_and_marks() {
        assert!(is_simple_text("fn main() {\tlet é = 1; }"));
        assert!(!is_simple_text("नमस्ते"));
        assert!(!is_simple_text("e\u{0301}"));
        assert!(!is_simple_text("مرحبا"));
        assert!(!is_simple_text("👍🏽"));
    }

    #[test]
    fn proportional_advances_are_not_monospace() {
        assert!(is_monospace(|_| px(8.)));
        assert!(!is_monospace(|ch| if ch == 'i' { px(3.) } else { px(8.) }));
    }
}
