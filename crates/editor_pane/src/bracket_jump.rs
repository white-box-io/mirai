//! VS Code's "Go to Bracket" (Ctrl+Shift+\) and "Select to Bracket": jump to the partner of the bracket at the
//! cursor, or to the closer of the block the cursor is in; select a whole block, brackets included.

use gpui_kit::*;

use crate::{EditorPane, bracket_colors};

actions!(editor_pane, [GoToBracket, SelectToBracket]);

/// Where Go to Bracket puts the caret: on the partner of a bracket the caret touches (before or after it),
/// else on the closer of the innermost block around the caret.
pub(crate) fn bracket_target(pairs: &[(usize, usize)], cursor: usize) -> Option<usize> {
    let touching = |at: usize| pairs.iter().find_map(|&(open, close)| if open == at { Some(close) } else if close == at { Some(open) } else { None });
    if let Some(partner) = touching(cursor) {
        return Some(partner);
    }
    if cursor > 0 {
        if let Some(partner) = touching(cursor - 1) {
            return Some(partner);
        }
    }
    bracket_colors::innermost_pair(pairs, cursor).map(|(_, close)| close)
}

/// The block Select to Bracket selects: from the opener through the closer of the innermost pair at the cursor.
pub(crate) fn bracket_block(pairs: &[(usize, usize)], cursor: usize) -> Option<std::ops::Range<usize>> {
    bracket_colors::innermost_pair(pairs, cursor).map(|(open, close)| open..close + 1)
}

impl EditorPane {
    pub(crate) fn go_to_bracket(&mut self, select: bool, cx: &mut Context<Self>) {
        let Some(file) = self.files.get(self.active).filter(|file| !file.large_readonly) else { return };
        file.editor.update(cx, |state, cx| {
            let text = state.value();
            let pairs = bracket_colors::bracket_pairs(&text);
            let cursor = state.cursor();
            if select {
                if let Some(block) = bracket_block(&pairs, cursor) {
                    state.set_selected_range(block, cx);
                }
            } else if let Some(target) = bracket_target(&pairs, cursor) {
                state.set_selected_range(target..target, cx);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn jumps_between_partners_and_out_of_blocks() {
        let text = "if (a) { b(c); }";
        let pairs = bracket_colors::bracket_pairs(text);
        let open_paren = text.find('(').unwrap();
        let close_paren = text.find(')').unwrap();
        assert_eq!(bracket_target(&pairs, open_paren), Some(close_paren));
        assert_eq!(bracket_target(&pairs, close_paren + 1), Some(open_paren));
        let inside_braces = text.find('b').unwrap();
        assert_eq!(bracket_target(&pairs, inside_braces), Some(text.rfind('}').unwrap()));
        assert_eq!(bracket_target(&pairs, 0), None);
        let block = bracket_block(&pairs, inside_braces).unwrap();
        assert_eq!(&text[block], "{ b(c); }");
    }
}
