//! VS Code's folding commands: fold / unfold at the cursor (Ctrl+Shift+[ / ]), recursively (Ctrl+K Ctrl+[ / ]),
//! fold all (Ctrl+K Ctrl+0), unfold all (Ctrl+K Ctrl+J) and fold level 1 to 5 (Ctrl+K Ctrl+1..5).
//! The editor core knows the foldable ranges; these pick which start lines to fold. Pure parts are tested.

use gpui_component::input::FoldRange;
use gpui_kit::*;

use crate::EditorPane;

actions!(editor_pane, [Fold, Unfold, FoldRecursively, UnfoldRecursively, FoldAll, UnfoldAll, FoldLevel1, FoldLevel2, FoldLevel3, FoldLevel4, FoldLevel5]);

/// Which folding command runs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum FoldCommand {
    Fold,
    Unfold,
    FoldRecursively,
    UnfoldRecursively,
    FoldAll,
    UnfoldAll,
    Level(usize),
}

fn contains(outer: &FoldRange, inner: &FoldRange) -> bool {
    outer.start_line <= inner.start_line && inner.end_line <= outer.end_line && outer != inner
}

fn contains_line(range: &FoldRange, line: usize) -> bool {
    range.start_line <= line && line <= range.end_line
}

/// How many other ranges hold this one: 0 for a top-level block.
pub(crate) fn depth(candidates: &[FoldRange], range: &FoldRange) -> usize {
    candidates.iter().filter(|outer| contains(outer, range)).count()
}

/// The innermost range holding `line`.
pub(crate) fn innermost_at(candidates: &[FoldRange], line: usize) -> Option<FoldRange> {
    candidates.iter().filter(|range| contains_line(range, line)).min_by_key(|range| range.end_line - range.start_line).copied()
}

/// The start lines a command folds or unfolds, and which of the two it does.
pub(crate) fn plan(command: FoldCommand, candidates: &[FoldRange], folded: &[FoldRange], cursor_line: usize) -> (Vec<usize>, bool) {
    let starts = |ranges: Vec<&FoldRange>| ranges.into_iter().map(|range| range.start_line).collect::<Vec<_>>();
    match command {
        FoldCommand::Fold => {
            // The innermost open block at the cursor, so pressing again folds the next block out.
            let open: Vec<FoldRange> = candidates.iter().filter(|range| !folded.contains(range)).copied().collect();
            (innermost_at(&open, cursor_line).map(|range| vec![range.start_line]).unwrap_or_default(), true)
        }
        FoldCommand::Unfold => {
            let lines = folded.iter().filter(|range| contains_line(range, cursor_line)).map(|range| range.start_line).collect();
            (lines, false)
        }
        FoldCommand::FoldRecursively | FoldCommand::UnfoldRecursively => {
            let Some(outer) = innermost_at(candidates, cursor_line) else { return (Vec::new(), true) };
            let inside: Vec<&FoldRange> = candidates.iter().filter(|range| **range == outer || contains(&outer, range)).collect();
            (starts(inside), command == FoldCommand::FoldRecursively)
        }
        FoldCommand::FoldAll => (starts(candidates.iter().collect()), true),
        FoldCommand::UnfoldAll => (starts(folded.iter().collect()), false),
        FoldCommand::Level(level) => {
            // As in VS Code, the block the cursor is in stays open.
            let at_level = candidates.iter().filter(|range| depth(candidates, range) + 1 == level && !contains_line(range, cursor_line)).collect();
            (starts(at_level), true)
        }
    }
}

impl EditorPane {
    pub(crate) fn run_fold_command(&mut self, command: FoldCommand, cx: &mut Context<Self>) {
        let Some(file) = self.files.get(self.active) else { return };
        file.editor.update(cx, |state, cx| {
            let cursor_line = state.cursor_position().line as usize;
            let (lines, fold) = plan(command, &state.fold_candidates(), &state.folded_ranges(), cursor_line);
            state.set_folds(&lines, fold, cx);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ranges() -> Vec<FoldRange> {
        // fn a() { 0..10, with an if at 2..5 and a loop inside it at 3..4 }, fn b() { 12..20 }
        vec![FoldRange::new(0, 10), FoldRange::new(2, 5), FoldRange::new(3, 4), FoldRange::new(12, 20)]
    }

    #[::core::prelude::v1::test]
    fn depth_counts_the_blocks_around() {
        let all = ranges();
        assert_eq!(depth(&all, &all[0]), 0);
        assert_eq!(depth(&all, &all[1]), 1);
        assert_eq!(depth(&all, &all[2]), 2);
        assert_eq!(innermost_at(&all, 3), Some(FoldRange::new(3, 4)));
        assert_eq!(innermost_at(&all, 11), None);
    }

    #[::core::prelude::v1::test]
    fn fold_at_cursor_takes_the_next_open_block_out() {
        let all = ranges();
        assert_eq!(plan(FoldCommand::Fold, &all, &[], 3), (vec![3], true));
        assert_eq!(plan(FoldCommand::Fold, &all, &[FoldRange::new(3, 4)], 3), (vec![2], true));
        assert_eq!(plan(FoldCommand::Unfold, &all, &[FoldRange::new(2, 5)], 3), (vec![2], false));
    }

    #[::core::prelude::v1::test]
    fn levels_all_and_recursive() {
        let all = ranges();
        assert_eq!(plan(FoldCommand::Level(1), &all, &[], 11), (vec![0, 12], true));
        assert_eq!(plan(FoldCommand::Level(1), &all, &[], 15), (vec![0], true));
        assert_eq!(plan(FoldCommand::Level(2), &all, &[], 15), (vec![2], true));
        assert_eq!(plan(FoldCommand::FoldAll, &all, &[], 0).0, vec![0, 2, 3, 12]);
        assert_eq!(plan(FoldCommand::FoldRecursively, &all, &[], 1), (vec![0, 2, 3], true));
        assert_eq!(plan(FoldCommand::UnfoldAll, &all, &[FoldRange::new(12, 20)], 0), (vec![12], false));
    }
}
