//! The split pane keeps its own `EditorState`. One state drawn by two editors fought over its
//! layout (wrap width, bounds, scroll): every frame re-wrapped the whole file and asked for another
//! frame. Now each edit in one state is replayed into the other, with a guard so it does not echo back.

use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;

use gpui_component::input::{EditorState, InputEditsEvent, RopeExt as _, TabSize};
use gpui_kit::*;

use crate::{EditorPane, OpenFile};

pub(crate) struct SplitMirror {
    pub path: PathBuf,
    pub editor: Entity<EditorState>,
    source_id: EntityId,
    _subscriptions: [Subscription; 2],
}

impl SplitMirror {
    pub fn follows(&self, file: &OpenFile) -> bool {
        self.path == file.path && self.source_id == file.editor.entity_id()
    }
}

impl EditorPane {
    /// Makes (or drops) the second editor so it matches the file the split shows.
    pub(crate) fn ensure_split_mirror(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.split.clone() else {
            self.split_mirror = None;
            return;
        };
        let Some(file) = self.files.iter().find(|file| file.path == path) else {
            self.split_mirror = None;
            return;
        };
        if self.split_mirror.as_ref().is_some_and(|mirror| mirror.follows(file)) {
            return;
        }
        let source = file.editor.clone();
        let mirror = self.new_mirror_editor(file, window, cx);
        let syncing = Rc::new(Cell::new(false));
        let forward = mirror_edits(&source, &mirror, syncing.clone(), window, cx);
        let backward = mirror_edits(&mirror, &source, syncing, window, cx);
        self.split_mirror = Some(SplitMirror { path, editor: mirror, source_id: source.entity_id(), _subscriptions: [forward, backward] });
    }

    fn new_mirror_editor(&self, file: &OpenFile, window: &mut Window, cx: &mut Context<Self>) -> Entity<EditorState> {
        let text = file.editor.read(cx).text().to_string();
        let language = if file.large_readonly { "text" } else { crate::language::name_for(&file.path) };
        let soft_wrap = self.soft_wrap && !file.heavy;
        let (tab_size, show_whitespace) = (self.tab_size, self.show_whitespace);
        let mirror = cx.new(|cx| {
            crate::textmate_highlighter::new_editor_state(window, cx)
                .language(language)
                .line_number(true)
                .indent_guides(true)
                .folding(true)
                .searchable(true)
                .replaceable(true)
                .soft_wrap(soft_wrap)
                .tab_size(TabSize { tab_size, hard_tabs: false })
                .show_whitespaces(show_whitespace)
                .context_menu(false)
                .default_value(text)
        });
        highlight_after_first_frame(&mirror, language, window);
        mirror
    }
}

/// The highlighter factory arrives with the first drawn `Editor`; asking again once it is
/// installed makes sure the split pane gets syntax colours like the tab.
fn highlight_after_first_frame(mirror: &Entity<EditorState>, language: &'static str, window: &mut Window) {
    let mirror = mirror.downgrade();
    window.on_next_frame(move |_, cx| {
        mirror.update(cx, |state, cx| state.set_highlighter(language, cx)).ok();
    });
}

/// Replays every edit of `from` into `to`. `syncing` is shared by both directions, so a replayed
/// edit is not sent back.
fn mirror_edits(from: &Entity<EditorState>, to: &Entity<EditorState>, syncing: Rc<Cell<bool>>, window: &mut Window, cx: &mut Context<EditorPane>) -> Subscription {
    let to = to.downgrade();
    cx.subscribe_in(from, window, move |_, _, event: &InputEditsEvent, window, cx| {
        if syncing.get() {
            return;
        }
        let Some(to) = to.upgrade() else { return };
        syncing.set(true);
        to.update(cx, |state, cx| {
            for (edit, text_after) in event.edits() {
                let new_text = text_after.slice(edit.start_byte..edit.new_end_byte).to_string();
                replay_edit(state, edit.start_byte..edit.old_end_byte, &new_text, window, cx);
            }
        });
        syncing.set(false);
    })
}

/// Applies one edit without moving the caret or the view of the pane it lands in.
fn replay_edit(state: &mut EditorState, range: std::ops::Range<usize>, new_text: &str, window: &mut Window, cx: &mut Context<EditorState>) {
    let length = state.text().len();
    if range.end > length {
        return;
    }
    let selection = state.selected_range();
    let scroll = state.scroll_offset();
    let shift = |offset: usize| shifted_offset(offset, &range, new_text.len());
    state.set_selected_range(range.clone(), cx);
    state.replace(new_text.to_string(), window, cx);
    let new_length = state.text().len();
    let clip = |offset: usize| state.text().char_index_to_offset(state.text().offset_to_char_index(offset.min(new_length)));
    let restored = clip(shift(selection.start))..clip(shift(selection.end));
    state.set_selected_range(restored, cx);
    state.set_scroll_offset(scroll, cx);
}

/// Where `offset` ends up after `range` is replaced by `new_length` bytes.
fn shifted_offset(offset: usize, range: &std::ops::Range<usize>, new_length: usize) -> usize {
    if offset <= range.start {
        offset
    } else if offset >= range.end {
        offset - range.len() + new_length
    } else {
        range.start + new_length
    }
}

#[cfg(test)]
mod tests {
    use super::shifted_offset;

    #[::core::prelude::v1::test]
    fn caret_moves_with_edits_before_it() {
        assert_eq!(shifted_offset(2, &(5..7), 4), 2);
        assert_eq!(shifted_offset(10, &(5..7), 4), 12);
        assert_eq!(shifted_offset(6, &(5..7), 0), 5);
    }
}
