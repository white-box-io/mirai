//! Lines of two texts lined up for a side-by-side view, with filler on the shorter side.

use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowKind {
    Same,
    Removed,
    Added,
    Modified,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub number: usize,
    pub text: String,
}

/// One screen row. `None` on a side means a blank filler row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SideRow {
    pub left: Option<Line>,
    pub right: Option<Line>,
    pub kind: RowKind,
    /// Changed parts of the left line's text (byte ranges), for in-line highlights on a modified row.
    pub left_parts: Vec<Range<usize>>,
    /// Changed parts of the right line's text, the same way.
    pub right_parts: Vec<Range<usize>>,
}

/// The two texts lined up row by row, using VS Code's line diff (crates/vscode_diff).
pub fn align_lines(old_text: &str, new_text: &str) -> Vec<SideRow> {
    let old_lines: Vec<&str> = old_text.split_inclusive('\n').collect();
    let new_lines: Vec<&str> = new_text.split_inclusive('\n').collect();
    let mut rows = Vec::new();
    let (mut old_at, mut new_at) = (0, 0);
    for change in vscode_diff::line_changes(old_text, new_text) {
        while old_at < change.old.start && new_at < change.new.start {
            rows.push(row(line(&old_lines, old_at), line(&new_lines, new_at), RowKind::Same));
            old_at += 1;
            new_at += 1;
        }
        let (old_len, new_len) = (change.old.len(), change.new.len());
        for offset in 0..old_len.max(new_len) {
            let left_index = (offset < old_len).then_some(change.old.start + offset);
            let right_index = (offset < new_len).then_some(change.new.start + offset);
            let left = left_index.and_then(|index| line(&old_lines, index));
            let right = right_index.and_then(|index| line(&new_lines, index));
            let kind = match (&left, &right) {
                (Some(_), Some(_)) => RowKind::Modified,
                (Some(_), None) => RowKind::Removed,
                _ => RowKind::Added,
            };
            let mut side_row = row(left, right, kind);
            if kind == RowKind::Modified {
                side_row.left_parts = parts_of(&change.old_parts, left_index);
                side_row.right_parts = parts_of(&change.new_parts, right_index);
            }
            rows.push(side_row);
        }
        old_at = change.old.end;
        new_at = change.new.end;
    }
    while old_at < old_lines.len() && new_at < new_lines.len() {
        rows.push(row(line(&old_lines, old_at), line(&new_lines, new_at), RowKind::Same));
        old_at += 1;
        new_at += 1;
    }
    rows
}

fn parts_of(parts: &[(usize, Range<usize>)], index: Option<usize>) -> Vec<Range<usize>> {
    let Some(index) = index else { return Vec::new() };
    parts.iter().filter(|(line, _)| *line == index).map(|(_, range)| range.clone()).collect()
}

/// (added, removed) line counts. A modified pair counts once on each side.
pub fn count_changes(rows: &[SideRow]) -> (usize, usize) {
    let added = rows.iter().filter(|row| row.right.is_some() && row.kind != RowKind::Same).count();
    let removed = rows.iter().filter(|row| row.left.is_some() && row.kind != RowKind::Same).count();
    (added, removed)
}

fn row(left: Option<Line>, right: Option<Line>, kind: RowKind) -> SideRow {
    SideRow { left, right, kind, left_parts: Vec::new(), right_parts: Vec::new() }
}

fn line(lines: &[&str], index: usize) -> Option<Line> {
    lines.get(index).map(|text| Line { number: index + 1, text: text.trim_end_matches(['\r', '\n']).to_string() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(rows: &[SideRow]) -> Vec<(Option<&str>, Option<&str>, RowKind)> {
        rows.iter().map(|row| (row.left.as_ref().map(|line| line.text.as_str()), row.right.as_ref().map(|line| line.text.as_str()), row.kind)).collect()
    }

    #[test]
    fn equal_texts_have_only_same_rows() {
        let rows = align_lines("a\nb\n", "a\nb\n");
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|row| row.kind == RowKind::Same));
        assert_eq!(count_changes(&rows), (0, 0));
    }

    #[test]
    fn added_line_gets_left_filler() {
        let rows = align_lines("a\nc\n", "a\nb\nc\n");
        assert_eq!(texts(&rows), vec![(Some("a"), Some("a"), RowKind::Same), (None, Some("b"), RowKind::Added), (Some("c"), Some("c"), RowKind::Same)]);
        assert_eq!(rows[1].right.as_ref().map(|line| line.number), Some(2));
        assert_eq!(count_changes(&rows), (1, 0));
    }

    #[test]
    fn removed_line_gets_right_filler() {
        let rows = align_lines("a\nb\nc\n", "a\nc\n");
        assert_eq!(texts(&rows)[1], (Some("b"), None, RowKind::Removed));
        assert_eq!(count_changes(&rows), (0, 1));
    }

    #[test]
    fn changed_line_is_a_modified_pair() {
        let rows = align_lines("a\nold\nz\n", "a\nnew\nz\n");
        assert_eq!(texts(&rows)[1], (Some("old"), Some("new"), RowKind::Modified));
        assert_eq!(count_changes(&rows), (1, 1));
    }

    #[test]
    fn uneven_replace_pads_the_short_side() {
        let rows = align_lines("x\ny\n", "p\n");
        assert_eq!(texts(&rows), vec![(Some("x"), Some("p"), RowKind::Modified), (Some("y"), None, RowKind::Removed)]);
    }

    #[test]
    fn modified_rows_carry_the_changed_words() {
        let rows = align_lines("a\nlet x = 1;\nz\n", "a\nlet x = 42;\nz\n");
        assert_eq!(rows[1].kind, RowKind::Modified);
        let left: String = rows[1].left_parts.iter().map(|range| &"let x = 1;"[range.clone()]).collect();
        let right: String = rows[1].right_parts.iter().map(|range| &"let x = 42;"[range.clone()]).collect();
        assert_eq!((left.as_str(), right.as_str()), ("1", "42"));
        assert!(rows[0].left_parts.is_empty() && rows[2].right_parts.is_empty());
    }

    #[test]
    fn line_numbers_follow_each_side() {
        let rows = align_lines("a\nb\nc\n", "z\na\nc\nd\n");
        let numbers: Vec<(Option<usize>, Option<usize>)> = rows.iter().map(|row| (row.left.as_ref().map(|line| line.number), row.right.as_ref().map(|line| line.number))).collect();
        assert_eq!(numbers.first(), Some(&(None, Some(1))));
        assert_eq!(numbers.last(), Some(&(None, Some(4))));
        assert_eq!(rows.iter().filter(|row| row.kind == RowKind::Same).count(), 2);
    }
}
