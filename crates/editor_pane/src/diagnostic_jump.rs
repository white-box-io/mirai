//! F8 / Shift+F8: move the cursor to the next or previous problem in the file, wrapping around.

use lsp_types::Position;

use super::*;

/// The problem start after (or before) `cursor`, wrapping at the file's ends. `starts` need not be sorted.
pub(crate) fn next_problem(starts: &[Position], cursor: Position, forward: bool) -> Option<Position> {
    let mut sorted: Vec<Position> = starts.to_vec();
    sorted.sort_by_key(|start| (start.line, start.character));
    sorted.dedup();
    let key = |position: &Position| (position.line, position.character);
    if forward {
        sorted.iter().find(|start| key(start) > key(&cursor)).or(sorted.first()).copied()
    } else {
        sorted.iter().rev().find(|start| key(start) < key(&cursor)).or(sorted.last()).copied()
    }
}

impl EditorPane {
    pub fn jump_to_problem(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let index = self.active;
        let Some(file) = self.files.get(index) else { return };
        let Some(server) = &file.server else { return };
        let starts: Vec<Position> = server.client.diagnostics(&file.path).iter().map(|diagnostic| diagnostic.range.start).collect();
        let editor = file.editor.read(cx);
        let cursor = text_edits::offset_to_position(&editor.value(), editor.cursor());
        let Some(target) = next_problem(&starts, cursor, forward) else { return };
        self.record_nav_position(cx);
        self.place_cursor(index, target, window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::next_problem;
    use lsp_types::Position;

    fn at(line: u32, character: u32) -> Position {
        Position { line, character }
    }

    #[::core::prelude::v1::test]
    fn forward_finds_the_next_problem_and_wraps() {
        let starts = [at(9, 0), at(2, 4)];
        assert_eq!(next_problem(&starts, at(0, 0), true), Some(at(2, 4)));
        assert_eq!(next_problem(&starts, at(2, 4), true), Some(at(9, 0)));
        assert_eq!(next_problem(&starts, at(20, 0), true), Some(at(2, 4)));
    }

    #[::core::prelude::v1::test]
    fn backward_finds_the_previous_problem_and_wraps() {
        let starts = [at(2, 4), at(9, 0)];
        assert_eq!(next_problem(&starts, at(9, 0), false), Some(at(2, 4)));
        assert_eq!(next_problem(&starts, at(1, 0), false), Some(at(9, 0)));
    }

    #[::core::prelude::v1::test]
    fn no_problems_means_no_jump() {
        assert_eq!(next_problem(&[], at(0, 0), true), None);
    }
}
