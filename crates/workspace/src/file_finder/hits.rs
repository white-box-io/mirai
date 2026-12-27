//! A file match and the bold letters that show why it matched.

use gpui_kit::component::h_flex;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

#[derive(Clone)]
pub(super) struct Hit {
    pub(super) relative: String,
    pub(super) name: String,
    pub(super) folder: String,
    pub(super) name_positions: Vec<usize>,
}

pub(super) fn make_hit(relative: &str, positions: &[usize]) -> Hit {
    let (folder, name) = relative.rsplit_once('/').unwrap_or(("", relative));
    let name_offset = if folder.is_empty() { 0 } else { folder.chars().count() + 1 };
    let name_positions = positions.iter().filter(|position| **position >= name_offset).map(|position| position - name_offset).collect();
    Hit { relative: relative.to_string(), name: name.to_string(), folder: folder.to_string(), name_positions }
}

/// The name cut into (text, matched) pieces so matched letters can be drawn bold.
pub(super) fn highlight_runs(name: &str, positions: &[usize]) -> Vec<(String, bool)> {
    let mut runs: Vec<(String, bool)> = Vec::new();
    for (index, character) in name.chars().enumerate() {
        let matched = positions.contains(&index);
        match runs.last_mut() {
            Some((text, last_matched)) if *last_matched == matched => text.push(character),
            _ => runs.push((character.to_string(), matched)),
        }
    }
    runs
}

pub(crate) fn bold_matches(text: &str, positions: &[usize]) -> impl IntoElement + use<> {
    let runs = highlight_runs(text, positions);
    h_flex().flex_none().children(runs.into_iter().map(|(text, matched)| div().when(matched, |piece| piece.font_weight(FontWeight::BOLD)).child(text)))
}
