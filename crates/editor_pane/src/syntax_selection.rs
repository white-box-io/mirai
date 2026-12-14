//! Shift+Alt+Right / Shift+Alt+Left: grow or shrink the selection by syntax node.

use std::ops::Range;

use crate::EditorPane;
use gpui_kit::*;
use tree_sitter::Tree;

/// Selections before each expand, so shrink can go back step by step.
#[derive(Default)]
pub struct SelectionHistory {
    previous: Vec<Range<usize>>,
    expanded: Option<Range<usize>>,
}

impl SelectionHistory {
    pub fn record_expand(&mut self, current: Range<usize>, next: Range<usize>) {
        if self.expanded.as_ref() != Some(&current) {
            self.previous.clear();
        }
        self.previous.push(current);
        self.expanded = Some(next);
    }

    pub fn step_back(&mut self, current: Range<usize>) -> Option<Range<usize>> {
        if self.expanded.as_ref() != Some(&current) {
            self.previous.clear();
            return None;
        }
        let previous = self.previous.pop()?;
        self.expanded = Some(previous.clone());
        Some(previous)
    }
}

/// The smallest named node that strictly contains `range`, as its byte range.
pub fn expand_range(tree: &Tree, range: Range<usize>) -> Option<Range<usize>> {
    let mut node = tree.root_node().descendant_for_byte_range(range.start, range.end)?;
    loop {
        let node_range = node.byte_range();
        let contains = node_range.start <= range.start && range.end <= node_range.end;
        if node.is_named() && contains && node_range != range {
            return Some(node_range);
        }
        node = node.parent()?;
    }
}

impl EditorPane {
    pub fn expand_selection(&mut self, cx: &mut Context<Self>) {
        let Some(file) = self.files.get(self.active) else { return };
        let editor = file.editor.clone();
        let (current, tree) = {
            let state = editor.read(cx);
            (state.selected_range(), state.syntax_tree())
        };
        let Some(tree) = tree else { return };
        let Some(next) = expand_range(&tree, current.clone()) else { return };
        self.syntax_selection.record_expand(current, next.clone());
        editor.update(cx, |state, cx| state.set_selected_range(next, cx));
    }

    pub fn shrink_selection(&mut self, cx: &mut Context<Self>) {
        let Some(file) = self.files.get(self.active) else { return };
        let editor = file.editor.clone();
        let current = editor.read(cx).selected_range();
        let Some(previous) = self.syntax_selection.step_back(current) else { return };
        editor.update(cx, |state, cx| state.set_selected_range(previous, cx));
    }
}

#[::core::prelude::v1::test]
fn expand_then_shrink_returns_previous_selection() {
    let mut history = SelectionHistory::default();
    history.record_expand(2..3, 0..10);
    assert_eq!(history.step_back(0..10), Some(2..3));
}

#[::core::prelude::v1::test]
fn shrink_with_empty_history_is_none() {
    let mut history = SelectionHistory::default();
    assert_eq!(history.step_back(2..3), None);
}

#[::core::prelude::v1::test]
fn shrink_after_other_selection_clears_history() {
    let mut history = SelectionHistory::default();
    history.record_expand(2..3, 0..10);
    assert_eq!(history.step_back(5..6), None);
    assert_eq!(history.step_back(0..10), None);
}

#[::core::prelude::v1::test]
fn repeated_expand_then_shrink_walks_back_each_step() {
    let mut history = SelectionHistory::default();
    history.record_expand(2..3, 0..10);
    history.record_expand(0..10, 0..20);
    assert_eq!(history.step_back(0..20), Some(0..10));
    assert_eq!(history.step_back(0..10), Some(2..3));
    assert_eq!(history.step_back(2..3), None);
}
