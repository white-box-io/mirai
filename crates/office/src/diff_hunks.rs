//! Groups side-by-side rows into GitHub-style hunks: changed rows plus a few rows of context.

use crate::side_by_side::{Line, RowKind, SideRow};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hunk {
    pub old_start: usize,
    pub old_len: usize,
    pub new_start: usize,
    pub new_len: usize,
    pub rows: Vec<SideRow>,
}

pub fn group_hunks(rows: &[SideRow], context: usize) -> Vec<Hunk> {
    merged_windows(rows, context).into_iter().map(|(start, end)| make_hunk(&rows[start..end])).collect()
}

pub fn hunk_header(hunk: &Hunk) -> String {
    format!("@@ -{},{} +{},{} @@", hunk.old_start, hunk.old_len, hunk.new_start, hunk.new_len)
}

/// Half-open row ranges around each change. Ranges that touch or overlap become one.
fn merged_windows(rows: &[SideRow], context: usize) -> Vec<(usize, usize)> {
    let mut windows: Vec<(usize, usize)> = Vec::new();
    for index in change_indices(rows) {
        let start = index.saturating_sub(context);
        let end = (index + context + 1).min(rows.len());
        match windows.last_mut() {
            Some(last) if start <= last.1 => last.1 = last.1.max(end),
            _ => windows.push((start, end)),
        }
    }
    windows
}

fn change_indices(rows: &[SideRow]) -> Vec<usize> {
    rows.iter().enumerate().filter(|(_, row)| row.kind != RowKind::Same).map(|(index, _)| index).collect()
}

fn make_hunk(rows: &[SideRow]) -> Hunk {
    let (old_start, old_len) = side_range(rows.iter().filter_map(|row| row.left.as_ref()));
    let (new_start, new_len) = side_range(rows.iter().filter_map(|row| row.right.as_ref()));
    Hunk { old_start, old_len, new_start, new_len, rows: rows.to_vec() }
}

/// (first line number, line count). An empty side gives start 0.
fn side_range<'a>(lines: impl Iterator<Item = &'a Line>) -> (usize, usize) {
    let numbers: Vec<usize> = lines.map(|line| line.number).collect();
    (numbers.first().copied().unwrap_or(0), numbers.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::side_by_side::align_lines;

    fn texts_with_changes(total: usize, changed: &[usize]) -> (String, String) {
        let old: String = (1..=total).map(|number| format!("line {number}\n")).collect();
        let new: String = (0..total).map(|index| if changed.contains(&index) { format!("changed {}\n", index + 1) } else { format!("line {}\n", index + 1) }).collect();
        (old, new)
    }

    fn hunks_for(total: usize, changed: &[usize]) -> Vec<Hunk> {
        let (old, new) = texts_with_changes(total, changed);
        group_hunks(&align_lines(&old, &new), 3)
    }

    #[test]
    fn no_changes_gives_no_hunks() {
        let rows = align_lines("a\nb\n", "a\nb\n");
        assert!(group_hunks(&rows, 3).is_empty());
    }

    #[test]
    fn change_in_middle_gets_three_lines_each_side() {
        let hunks = hunks_for(20, &[9]);
        assert_eq!(hunks.len(), 1);
        assert_eq!(hunks[0].rows.len(), 7);
        assert_eq!((hunks[0].old_start, hunks[0].old_len), (7, 7));
        assert_eq!((hunks[0].new_start, hunks[0].new_len), (7, 7));
    }

    #[test]
    fn changes_four_lines_apart_merge() {
        let hunks = hunks_for(20, &[5, 9]);
        assert_eq!(hunks.len(), 1);
        assert_eq!(hunks[0].rows.len(), 11);
    }

    #[test]
    fn changes_twenty_lines_apart_stay_separate() {
        let hunks = hunks_for(40, &[2, 22]);
        assert_eq!(hunks.len(), 2);
    }

    #[test]
    fn empty_old_side_starts_at_zero() {
        let rows = align_lines("", "a\nb\n");
        let hunks = group_hunks(&rows, 3);
        assert_eq!((hunks[0].old_start, hunks[0].old_len), (0, 0));
        assert_eq!((hunks[0].new_start, hunks[0].new_len), (1, 2));
    }

    #[test]
    fn header_text_matches_git_format() {
        let hunk = Hunk { old_start: 12, old_len: 7, new_start: 12, new_len: 9, rows: Vec::new() };
        assert_eq!(hunk_header(&hunk), "@@ -12,7 +12,9 @@");
    }
}
