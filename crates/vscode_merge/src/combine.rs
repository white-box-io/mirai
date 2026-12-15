// Mirai adapter for the ported merge model; not from rscode.
//! Mirai adapter: one conflict hunk (base, ours, theirs as text) through the merge model, for the conflict drawer.

use crate::{Input, LineEdit, MergeModel, State};

/// What the merge model makes of one conflict hunk. Texts end with a line break when ours did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HunkMerge {
    /// The hunk resolved without a real conflict: every change comes from one side, or both sides made the same
    /// change. None when both sides change the same base lines differently.
    pub auto: Option<String>,
    /// Both sides' changes applied to base, ours first where they start at the same place (VS Code's
    /// "Accept Combination"). None when the changes overlap inside a line.
    pub combined: Option<String>,
    /// The same with theirs first; None when it is the same text as `combined` or the changes overlap.
    pub combined_theirs_first: Option<String>,
    /// Base ranges both sides change differently.
    pub conflicts: usize,
}

fn to_lines(text: &str) -> Vec<String> {
    let text = text.replace("\r\n", "\n");
    if text.is_empty() {
        return Vec::new();
    }
    let body = text.strip_suffix('\n').unwrap_or(&text);
    body.split('\n').map(str::to_string).collect()
}

const ANCHOR: &str = "\u{0}mirai-merge-anchor";

/// Joins the result lines, without the anchor line merge_hunk put first.
fn to_text(lines: &[String], trailing_newline: bool, line_break: &str) -> String {
    let lines = lines.strip_prefix(&[String::from(ANCHOR)]).unwrap_or(lines);
    let mut text = lines.join(line_break);
    if trailing_newline && !lines.is_empty() {
        text.push_str(line_break);
    }
    text
}

/// Base with each edit applied; edits are in base order and do not overlap.
fn apply(base: &[String], edits: &[LineEdit]) -> Vec<String> {
    let mut lines = Vec::new();
    let mut next = 1;
    for edit in edits {
        let start = edit.range.start.max(next);
        lines.extend_from_slice(&base[(next - 1).min(base.len())..(start - 1).min(base.len())]);
        lines.extend(edit.lines.iter().cloned());
        next = edit.range.end.max(start);
    }
    lines.extend_from_slice(&base[(next - 1).min(base.len())..]);
    lines
}

/// The edit of each range for the state `pick` chooses; None when a range cannot take that state.
fn assemble(model: &MergeModel, pick: impl Fn(usize) -> State) -> Option<Vec<String>> {
    let mut edits = Vec::new();
    for index in 0..model.ranges.len() {
        let wanted = pick(index);
        let (edit, effective) = model.edit_for_base(index, wanted);
        if effective != wanted && !matches!(wanted, State::Base) {
            return None;
        }
        if let Some(edit) = edit {
            edits.push(edit);
        }
    }
    Some(apply(&model.base, &edits))
}

pub fn merge_hunk(base: &str, ours: &str, theirs: &str) -> HunkMerge {
    let trailing = ours.ends_with('\n') || (ours.is_empty() && theirs.ends_with('\n'));
    let line_break = if ours.contains("\r\n") || (ours.is_empty() && theirs.contains("\r\n")) { "\r\n" } else { "\n" };
    // The diff needs at least one line on each side, and a hunk side is often empty (both sides added lines where
    // there were none, or one side deleted the block). A shared first line keeps every side non-empty without
    // changing what differs; it is dropped from the results.
    let with_anchor = |text: &str| std::iter::once(String::from(ANCHOR)).chain(to_lines(text)).collect::<Vec<_>>();
    let model = MergeModel::new((1, 1, 1), with_anchor(base), with_anchor(ours), with_anchor(theirs));
    let one_side = |index: usize| {
        let range = &model.ranges[index];
        if range.input1_diffs.is_empty() {
            Some(State::Input2)
        } else if range.input2_diffs.is_empty() || model.is_equal_change(index) {
            Some(State::Input1)
        } else {
            None
        }
    };
    let conflicts = (0..model.ranges.len()).filter(|&index| one_side(index).is_none()).count();
    let auto = if conflicts == 0 { assemble(&model, |index| one_side(index).unwrap_or(State::Base)).map(|lines| to_text(&lines, trailing, line_break)) } else { None };
    let combined_with = |first: Input| assemble(&model, |index| one_side(index).unwrap_or(State::Both { first, smart: true })).map(|lines| to_text(&lines, trailing, line_break));
    let combined = combined_with(Input::One);
    let combined_theirs_first = combined_with(Input::Two).filter(|text| Some(text) != combined.as_ref());
    HunkMerge { auto, combined, combined_theirs_first, conflicts }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_sided_changes_merge_without_conflict() {
        let merge = merge_hunk("a\nb\nc\n", "a\nB\nc\n", "a\nb\nc\n");
        assert_eq!(merge.conflicts, 0);
        assert_eq!(merge.auto.as_deref(), Some("a\nB\nc\n"));
    }

    #[test]
    fn changes_to_different_lines_merge_without_conflict() {
        let merge = merge_hunk("a\nb\nc\nd\ne\n", "A\nb\nc\nd\ne\n", "a\nb\nc\nd\nE\n");
        assert_eq!(merge.auto.as_deref(), Some("A\nb\nc\nd\nE\n"));
    }

    #[test]
    fn same_change_on_both_sides_is_not_a_conflict() {
        let merge = merge_hunk("x = 1\n", "x = 2\n", "x = 2\n");
        assert_eq!(merge.conflicts, 0);
        assert_eq!(merge.auto.as_deref(), Some("x = 2\n"));
    }

    #[test]
    fn changes_to_different_words_of_one_line_combine() {
        let merge = merge_hunk("let total = price * count;\n", "let total = price * amount;\n", "let sum = price * count;\n");
        assert_eq!(merge.conflicts, 1);
        assert_eq!(merge.auto, None);
        assert_eq!(merge.combined.as_deref(), Some("let sum = price * amount;\n"));
    }

    #[test]
    fn overlapping_changes_do_not_combine() {
        let merge = merge_hunk("value = 1\n", "value = 2\n", "value = 3\n");
        assert_eq!(merge.conflicts, 1);
        assert_eq!(merge.combined, None);
        assert_eq!(merge.combined_theirs_first, None);
    }

    #[test]
    fn insertions_at_the_same_place_combine_in_both_orders() {
        let merge = merge_hunk("a\nz\n", "a\nours\nz\n", "a\ntheirs\nz\n");
        assert_eq!(merge.combined.as_deref(), Some("a\nours\ntheirs\nz\n"));
        assert_eq!(merge.combined_theirs_first.as_deref(), Some("a\ntheirs\nours\nz\n"));
    }

    #[test]
    fn additions_with_an_empty_base_combine_as_whole_lines() {
        let merge = merge_hunk("", "ours\n", "theirs\n");
        assert_eq!(merge.combined.as_deref(), Some("ours\ntheirs\n"));
        assert_eq!(merge.combined_theirs_first.as_deref(), Some("theirs\nours\n"));
    }

    #[test]
    fn one_side_deleting_the_block_takes_the_other_sides_change_only_by_choice() {
        let merge = merge_hunk("a\n", "", "A\n");
        assert_eq!(merge.conflicts, 1);
        assert_eq!(merge.auto, None);
    }

    #[test]
    fn windows_line_breaks_are_kept() {
        let merge = merge_hunk("a\r\nb\r\nc\r\n", "A\r\nb\r\nc\r\n", "a\r\nb\r\nC\r\n");
        assert_eq!(merge.auto.as_deref(), Some("A\r\nb\r\nC\r\n"));
    }

    #[test]
    fn adjacent_line_changes_that_git_calls_a_conflict_merge() {
        let merge = merge_hunk("one\ntwo\n", "ONE\ntwo\n", "one\nTWO\n");
        assert_eq!(merge.combined.as_deref(), Some("ONE\nTWO\n"));
    }
}
