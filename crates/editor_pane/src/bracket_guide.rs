//! Bracket pair guides like VS Code (`editor.guides.bracketPairs`): the pair around the cursor gets a frame on
//! both brackets and, when it spans several lines, a guide line through the lines between them.

use super::*;
use gpui_component::input::{RangeDecoration, RangeDecorationCollection, RangeDecorationStyle};

#[derive(Default)]
pub(crate) struct BracketGuide {
    /// Matched pairs from the last bracket scan (byte offsets of opener and closer).
    pairs: Vec<(usize, usize)>,
    /// The pair shown now, so a cursor move that keeps it changes nothing.
    shown: Option<(usize, usize)>,
    frames: Option<RangeDecorationCollection>,
}

impl EditorPane {
    /// Keeps the pairs from the bracket scan that runs after each edit.
    pub(crate) fn store_bracket_pairs(&mut self, editor_id: EntityId, text: &str, cx: &mut Context<Self>) {
        let Some(file) = self.files.iter_mut().find(|file| file.editor.entity_id() == editor_id) else { return };
        file.bracket_guide.pairs = bracket_colors::bracket_pairs(text);
        file.bracket_guide.shown = None;
        self.update_bracket_guide(editor_id, cx);
    }

    /// Shows the guide for the innermost pair around the cursor. Runs on every cursor move, so it does nothing
    /// unless the pair changed.
    pub(crate) fn update_bracket_guide(&mut self, editor_id: EntityId, cx: &mut Context<Self>) {
        let guides_on = self.options.bracket_guides;
        let Some(file) = self.files.iter_mut().find(|file| file.editor.entity_id() == editor_id) else { return };
        if file.large_readonly || file.heavy {
            return;
        }
        let state = file.editor.read(cx);
        let pair = if guides_on && state.selected_range().is_empty() {
            bracket_colors::innermost_pair(&file.bracket_guide.pairs, state.cursor())
        } else {
            None
        };
        if pair == file.bracket_guide.shown && file.bracket_guide.frames.is_some() {
            return;
        }
        file.bracket_guide.shown = pair;
        let color = cx.theme().muted_foreground.opacity(0.6);
        let frames: Vec<RangeDecoration> = pair
            .map(|(open, close)| {
                [open..open + 1, close..close + 1]
                    .into_iter()
                    .map(|range| RangeDecoration::new(range).with_style(RangeDecorationStyle::Frame).with_color(color))
                    .collect()
            })
            .unwrap_or_default();
        file.editor.update(cx, |state, cx| state.set_bracket_guide(pair, cx));
        match &file.bracket_guide.frames {
            Some(collection) => collection.set(frames, cx),
            None => {
                let collection = file.editor.update(cx, |state, cx| state.create_range_decorations_collection(frames, cx));
                file.bracket_guide.frames = Some(collection);
            }
        }
    }
}
