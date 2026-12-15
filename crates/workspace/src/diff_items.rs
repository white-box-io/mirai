//! The list items of the diff view: hunk headers, side-by-side rows and unified lines.

use office::diff_hunks::{Hunk, group_hunks, hunk_header};
use office::side_by_side::{Line, RowKind, SideRow};

pub(crate) const CONTEXT_LINES: usize = 3;

/// One list line: a hunk header, a side-by-side row or one unified line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum DiffItem {
    Header { text: String, hunk_index: usize },
    Row(SideRow),
    Unified { kind: RowKind, old_number: Option<usize>, new_number: Option<usize>, text: String, parts: Vec<std::ops::Range<usize>> },
}

pub(crate) fn diff_items(rows: &[SideRow], whole_file: bool) -> Vec<DiffItem> {
    if whole_file {
        return rows.iter().cloned().map(DiffItem::Row).collect();
    }
    group_hunks(rows, CONTEXT_LINES).into_iter().enumerate().flat_map(|(hunk_index, hunk)| hunk_items(hunk, hunk_index)).collect()
}

fn hunk_items(hunk: Hunk, hunk_index: usize) -> Vec<DiffItem> {
    let header = DiffItem::Header { text: hunk_header(&hunk), hunk_index };
    std::iter::once(header).chain(hunk.rows.into_iter().map(DiffItem::Row)).collect()
}

pub(crate) fn item_kind(item: &DiffItem) -> RowKind {
    match item {
        DiffItem::Header { .. } => RowKind::Same,
        DiffItem::Row(row) => row.kind,
        DiffItem::Unified { kind, .. } => *kind,
    }
}

/// Like GitHub: each run of changed rows shows all its removed lines, then all its added lines.
pub(crate) fn unified_items(items: &[DiffItem]) -> Vec<DiffItem> {
    let mut lines = Vec::new();
    let mut pending_added = Vec::new();
    for item in items {
        match item {
            DiffItem::Row(row) if row.kind != RowKind::Same => {
                lines.extend(removed_line(row));
                pending_added.extend(added_line(row));
            }
            DiffItem::Row(row) => {
                lines.append(&mut pending_added);
                lines.push(same_line(row));
            }
            other => {
                lines.append(&mut pending_added);
                lines.push(other.clone());
            }
        }
    }
    lines.append(&mut pending_added);
    lines
}

fn same_line(row: &SideRow) -> DiffItem {
    let text = row.left.as_ref().or(row.right.as_ref()).map(|line| line.text.clone()).unwrap_or_default();
    DiffItem::Unified { kind: RowKind::Same, old_number: row.left.as_ref().map(number_of), new_number: row.right.as_ref().map(number_of), text, parts: Vec::new() }
}

fn removed_line(row: &SideRow) -> Option<DiffItem> {
    let line = row.left.as_ref()?;
    Some(DiffItem::Unified { kind: RowKind::Removed, old_number: Some(line.number), new_number: None, text: line.text.clone(), parts: row.left_parts.clone() })
}

fn added_line(row: &SideRow) -> Option<DiffItem> {
    let line = row.right.as_ref()?;
    Some(DiffItem::Unified { kind: RowKind::Added, old_number: None, new_number: Some(line.number), text: line.text.clone(), parts: row.right_parts.clone() })
}

fn number_of(line: &Line) -> usize {
    line.number
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(number: usize, text: &str) -> Option<Line> {
        Some(Line { number, text: text.to_string() })
    }

    fn row(left: Option<Line>, right: Option<Line>, kind: RowKind) -> DiffItem {
        DiffItem::Row(SideRow { left, right, kind, left_parts: Vec::new(), right_parts: Vec::new() })
    }

    #[::core::prelude::v1::test]
    fn same_row_is_one_line_with_both_numbers() {
        let lines = unified_items(&[row(line(3, "a"), line(4, "a"), RowKind::Same)]);
        assert_eq!(lines, vec![DiffItem::Unified { kind: RowKind::Same, old_number: Some(3), new_number: Some(4), text: "a".into(), parts: Vec::new() }]);
    }

    #[::core::prelude::v1::test]
    fn changed_row_is_removed_then_added() {
        let lines = unified_items(&[row(line(1, "old"), line(1, "new"), RowKind::Modified)]);
        assert_eq!(
            lines,
            vec![
                DiffItem::Unified { kind: RowKind::Removed, old_number: Some(1), new_number: None, text: "old".into(), parts: Vec::new() },
                DiffItem::Unified { kind: RowKind::Added, old_number: None, new_number: Some(1), text: "new".into(), parts: Vec::new() },
            ]
        );
    }

    #[::core::prelude::v1::test]
    fn pure_add_has_only_new_number() {
        let lines = unified_items(&[row(None, line(7, "x"), RowKind::Added)]);
        assert_eq!(lines, vec![DiffItem::Unified { kind: RowKind::Added, old_number: None, new_number: Some(7), text: "x".into(), parts: Vec::new() }]);
    }

    #[::core::prelude::v1::test]
    fn pure_delete_has_only_old_number() {
        let lines = unified_items(&[row(line(5, "y"), None, RowKind::Removed)]);
        assert_eq!(lines, vec![DiffItem::Unified { kind: RowKind::Removed, old_number: Some(5), new_number: None, text: "y".into(), parts: Vec::new() }]);
    }

    #[::core::prelude::v1::test]
    fn run_of_changes_shows_all_removed_before_all_added() {
        let lines = unified_items(&[row(line(1, "a"), line(1, "A"), RowKind::Modified), row(line(2, "b"), line(2, "B"), RowKind::Modified), row(line(3, "c"), line(3, "c"), RowKind::Same)]);
        let texts: Vec<String> = lines.iter().map(|item| match item { DiffItem::Unified { text, .. } => text.clone(), _ => String::new() }).collect();
        assert_eq!(texts, vec!["a", "b", "A", "B", "c"]);
    }

    #[::core::prelude::v1::test]
    fn header_is_kept() {
        let header = DiffItem::Header { text: "@@".into(), hunk_index: 2 };
        assert_eq!(unified_items(std::slice::from_ref(&header)), vec![header]);
    }
}
