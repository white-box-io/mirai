//! Lines of two texts lined up for a side-by-side view, with filler on the shorter side.

use similar::{DiffOp, TextDiff};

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
}

pub fn align_lines(old_text: &str, new_text: &str) -> Vec<SideRow> {
    let diff = TextDiff::from_lines(old_text, new_text);
    let old_lines: Vec<&str> = diff.old_slices().to_vec();
    let new_lines: Vec<&str> = diff.new_slices().to_vec();
    let mut rows = Vec::new();
    for op in diff.ops() {
        match *op {
            DiffOp::Equal { old_index, new_index, len } => {
                rows.extend((0..len).map(|offset| row(line(&old_lines, old_index + offset), line(&new_lines, new_index + offset), RowKind::Same)));
            }
            DiffOp::Delete { old_index, old_len, .. } => {
                rows.extend((0..old_len).map(|offset| row(line(&old_lines, old_index + offset), None, RowKind::Removed)));
            }
            DiffOp::Insert { new_index, new_len, .. } => {
                rows.extend((0..new_len).map(|offset| row(None, line(&new_lines, new_index + offset), RowKind::Added)));
            }
            DiffOp::Replace { old_index, old_len, new_index, new_len } => {
                for offset in 0..old_len.max(new_len) {
                    let left = (offset < old_len).then(|| line(&old_lines, old_index + offset)).flatten();
                    let right = (offset < new_len).then(|| line(&new_lines, new_index + offset)).flatten();
                    let kind = match (&left, &right) {
                        (Some(_), Some(_)) => RowKind::Modified,
                        (Some(_), None) => RowKind::Removed,
                        _ => RowKind::Added,
                    };
                    rows.push(row(left, right, kind));
                }
            }
        }
    }
    rows
}

/// (added, removed) line counts. A modified pair counts once on each side.
pub fn count_changes(rows: &[SideRow]) -> (usize, usize) {
    let added = rows.iter().filter(|row| row.right.is_some() && row.kind != RowKind::Same).count();
    let removed = rows.iter().filter(|row| row.left.is_some() && row.kind != RowKind::Same).count();
    (added, removed)
}

fn row(left: Option<Line>, right: Option<Line>, kind: RowKind) -> SideRow {
    SideRow { left, right, kind }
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
}
