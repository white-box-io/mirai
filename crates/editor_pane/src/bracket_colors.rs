//! Bracket pair colours like VS Code (`editor.bracketPairColorization`): (), [] and {} take one of three colours
//! by nesting depth. Brackets inside strings and comments are skipped; an unmatched closer is left plain.

use gpui_kit::Hsla;
use std::ops::Range;

/// A bracket colour must reach this contrast against the editor background (WCAG large-text level).
const MIN_CONTRAST: f32 = 3.0;
const LIGHTNESS_STEP: f32 = 0.04;

/// Three bracket colours from the theme's base colours (yellow, magenta, blue), each made readable on the background.
pub fn palette(yellow: Hsla, magenta: Hsla, blue: Hsla, background: Hsla) -> [Hsla; 3] {
    [yellow, magenta, blue].map(|color| readable_on(color, background))
}

fn relative_luminance(color: Hsla) -> f32 {
    let rgb = color.to_rgb();
    let linear = |channel: f32| if channel <= 0.03928 { channel / 12.92 } else { ((channel + 0.055) / 1.055).powf(2.4) };
    0.2126 * linear(rgb.r) + 0.7152 * linear(rgb.g) + 0.0722 * linear(rgb.b)
}

fn contrast_ratio(first: Hsla, second: Hsla) -> f32 {
    let (first, second) = (relative_luminance(first), relative_luminance(second));
    (first.max(second) + 0.05) / (first.min(second) + 0.05)
}

/// Darkens the colour on a light background (lightens on a dark one) until it can be read.
fn readable_on(color: Hsla, background: Hsla) -> Hsla {
    let darken = relative_luminance(background) > 0.5;
    let mut adjusted = Hsla { a: 1.0, ..color };
    while contrast_ratio(adjusted, background) < MIN_CONTRAST {
        let next = if darken { adjusted.l - LIGHTNESS_STEP } else { adjusted.l + LIGHTNESS_STEP };
        if !(0.0..=1.0).contains(&next) {
            break;
        }
        adjusted.l = next;
    }
    adjusted
}

const RECOLOR_DELAY: std::time::Duration = std::time::Duration::from_millis(200);

impl crate::EditorPane {
    /// Recolours once typing pauses, instead of scanning the whole file on every key.
    pub(crate) fn schedule_bracket_colors(&mut self, editor_id: gpui_kit::EntityId, cx: &mut gpui_kit::Context<Self>) {
        let Some(file) = self.files.iter_mut().find(|file| file.editor.entity_id() == editor_id) else { return };
        file.bracket_task = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(RECOLOR_DELAY).await;
            this.update(cx, |pane, cx| pane.color_brackets(editor_id, cx)).ok();
        });
    }

    /// Bracket colours come from the theme, so every open file is recoloured when the theme changes.
    pub fn with_theme_watch(self, cx: &mut gpui_kit::Context<Self>) -> Self {
        cx.observe_global::<gpui_kit::component::Theme>(|pane, cx| pane.recolor_all_brackets(cx)).detach();
        self
    }

    fn recolor_all_brackets(&mut self, cx: &mut gpui_kit::Context<Self>) {
        let editor_ids: Vec<gpui_kit::EntityId> = self.files.iter().map(|file| file.editor.entity_id()).collect();
        for editor_id in editor_ids {
            self.schedule_bracket_colors(editor_id, cx);
        }
    }
}

/// Every bracket outside strings and comments with its nesting depth.
pub fn bracket_depths(text: &str) -> Vec<(Range<usize>, usize)> {
    let bytes = text.as_bytes();
    let mut found = Vec::new();
    let mut open: Vec<u8> = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            quote @ (b'"' | b'\'' | b'`') => index = skip_string(bytes, index, quote),
            b'/' if bytes.get(index + 1) == Some(&b'/') => index = skip_line(bytes, index),
            b'#' if !is_css_like_hash(bytes, index) => index = skip_line(bytes, index),
            b'/' if bytes.get(index + 1) == Some(&b'*') => index = skip_block_comment(bytes, index),
            byte @ (b'(' | b'[' | b'{') => {
                found.push((index..index + 1, open.len()));
                open.push(byte);
                index += 1;
            }
            byte @ (b')' | b']' | b'}') => {
                if open.last() == Some(&opening_of(byte)) {
                    open.pop();
                    found.push((index..index + 1, open.len()));
                }
                index += 1;
            }
            _ => index += 1,
        }
    }
    found
}

/// Every matched bracket pair as (opener offset, closer offset), in the order the closers appear.
pub fn bracket_pairs(text: &str) -> Vec<(usize, usize)> {
    let bytes = text.as_bytes();
    let mut open: Vec<usize> = Vec::new();
    let mut pairs = Vec::new();
    for (range, _) in bracket_depths(text) {
        match bytes[range.start] {
            b'(' | b'[' | b'{' => open.push(range.start),
            _ => {
                if let Some(start) = open.pop() {
                    pairs.push((start, range.start));
                }
            }
        }
    }
    pairs
}

/// The innermost pair around the cursor, counting a cursor just before the opener or just after the closer.
pub fn innermost_pair(pairs: &[(usize, usize)], cursor: usize) -> Option<(usize, usize)> {
    pairs
        .iter()
        .copied()
        .filter(|&(open, close)| open <= cursor && cursor <= close + 1)
        .min_by_key(|&(open, close)| close - open)
}

fn opening_of(closer: u8) -> u8 {
    match closer {
        b')' => b'(',
        b']' => b'[',
        _ => b'{',
    }
}

/// `#` starts a comment in PHP and shell, but not in CSS colours or ids (`#fff`, `#main`) or `#[attr]`.
fn is_css_like_hash(bytes: &[u8], index: usize) -> bool {
    bytes.get(index + 1).is_some_and(|next| next.is_ascii_alphanumeric() || *next == b'[' || *next == b'{')
}

fn skip_string(bytes: &[u8], start: usize, quote: u8) -> usize {
    let mut index = start + 1;
    while index < bytes.len() {
        match bytes[index] {
            b'\\' => index += 2,
            byte if byte == quote => return index + 1,
            b'\n' if quote != b'`' => return index + 1,
            _ => index += 1,
        }
    }
    bytes.len()
}

fn skip_line(bytes: &[u8], start: usize) -> usize {
    bytes[start..].iter().position(|byte| *byte == b'\n').map_or(bytes.len(), |offset| start + offset + 1)
}

fn skip_block_comment(bytes: &[u8], start: usize) -> usize {
    bytes[start + 2..].windows(2).position(|pair| pair == b"*/").map_or(bytes.len(), |offset| start + 2 + offset + 2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn depth_cycles_and_skips_strings_and_comments() {
        let text = "f(a[1], { b: \"(\" }) // (";
        let depths: Vec<(usize, usize)> = bracket_depths(text).into_iter().map(|(range, depth)| (range.start, depth)).collect();
        assert_eq!(depths, vec![(1, 0), (3, 1), (5, 1), (8, 1), (17, 1), (18, 0)]);
    }

    fn color(hue: f32, lightness: f32) -> Hsla {
        Hsla { h: hue, s: 1.0, l: lightness, a: 1.0 }
    }

    #[::core::prelude::v1::test]
    fn yellow_is_darkened_on_a_light_background() {
        let white = color(0.0, 1.0);
        let [yellow, magenta, blue] = palette(color(0.14, 0.5), color(0.83, 0.65), color(0.58, 0.55), white);
        for bracket in [yellow, magenta, blue] {
            assert!(contrast_ratio(bracket, white) >= MIN_CONTRAST);
        }
        assert!(yellow.l < 0.5);
    }

    #[::core::prelude::v1::test]
    fn readable_colors_stay_as_they_are() {
        let black = color(0.0, 0.0);
        let gold = color(0.14, 0.5);
        assert_eq!(readable_on(gold, black), gold);
    }

    #[::core::prelude::v1::test]
    fn dark_colors_are_lightened_on_a_dark_background() {
        let black = color(0.0, 0.0);
        assert!(contrast_ratio(readable_on(color(0.6, 0.15), black), black) >= MIN_CONTRAST);
    }

    #[::core::prelude::v1::test]
    fn pairs_and_the_innermost_one_around_the_cursor() {
        let text = "if (a) {\n  f([1]);\n}";
        let pairs = bracket_pairs(text);
        assert_eq!(pairs, vec![(3, 5), (13, 15), (12, 16), (7, 19)]);
        assert_eq!(innermost_pair(&pairs, 14), Some((13, 15)));
        assert_eq!(innermost_pair(&pairs, 11), Some((7, 19)));
        assert_eq!(innermost_pair(&pairs, 20), Some((7, 19)));
        assert_eq!(innermost_pair(&pairs, 1), None);
    }

    #[::core::prelude::v1::test]
    fn unmatched_closer_is_left_out() {
        assert!(bracket_depths(")").is_empty());
    }
}
