//! Stage or revert one hunk of a local git diff: builds a zero-context patch for `git apply`.

use office::side_by_side::{RowKind, SideRow};
use std::path::PathBuf;

/// Where a local working-copy diff lives, so a hunk can be applied with git.
#[derive(Clone)]
pub(crate) struct LocalRepo {
    pub(crate) top: PathBuf,
    pub(crate) path: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum HunkAction {
    Stage,
    Revert,
}

/// Only the HEAD against working copy diff can be staged or reverted; commit diffs cannot.
pub(crate) fn is_working_copy_title(title: &str) -> bool {
    title.ends_with("working copy")
}

pub(crate) fn path_from_title(title: &str) -> &str {
    title.split("  ").next().unwrap_or(title)
}

/// A patch with one section per run of changed rows. None when the rows hold no change.
pub(crate) fn build_hunk_patch(path: &str, rows: &[SideRow]) -> Option<String> {
    let sections: Vec<String> = changed_runs(rows).into_iter().map(|(start, end)| run_section(rows, start, end)).collect();
    if sections.is_empty() {
        return None;
    }
    Some(format!("diff --git a/{path} b/{path}\n--- a/{path}\n+++ b/{path}\n{}", sections.concat()))
}

/// Half-open ranges of consecutive rows that are not `Same`.
fn changed_runs(rows: &[SideRow]) -> Vec<(usize, usize)> {
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        if row.kind == RowKind::Same {
            continue;
        }
        match runs.last_mut() {
            Some(last) if last.1 == index => last.1 = index + 1,
            _ => runs.push((index, index + 1)),
        }
    }
    runs
}

fn run_section(rows: &[SideRow], start: usize, end: usize) -> String {
    let run = &rows[start..end];
    let removed: Vec<_> = run.iter().filter_map(|row| row.left.as_ref()).collect();
    let added: Vec<_> = run.iter().filter_map(|row| row.right.as_ref()).collect();
    let line_before = if start == 0 { None } else { rows.get(start - 1) };
    let old_start = removed.first().map_or_else(|| line_before.and_then(|row| row.left.as_ref()).map_or(0, |line| line.number), |line| line.number);
    let new_start = added.first().map_or_else(|| line_before.and_then(|row| row.right.as_ref()).map_or(0, |line| line.number), |line| line.number);
    let mut section = format!("@@ -{old_start},{} +{new_start},{} @@\n", removed.len(), added.len());
    for line in removed {
        section.push_str(&format!("-{}\n", line.text));
    }
    for line in added {
        section.push_str(&format!("+{}\n", line.text));
    }
    section
}

#[cfg(test)]
mod tests {
    use super::*;
    use office::side_by_side::align_lines;

    #[::core::prelude::v1::test]
    fn modified_line_becomes_remove_and_add() {
        let rows = align_lines("a\nb\nc\n", "a\nB\nc\n");
        let patch = build_hunk_patch("src/x.rs", &rows).unwrap();
        assert_eq!(patch, "diff --git a/src/x.rs b/src/x.rs\n--- a/src/x.rs\n+++ b/src/x.rs\n@@ -2,1 +2,1 @@\n-b\n+B\n");
    }

    #[::core::prelude::v1::test]
    fn pure_insertion_points_after_previous_line() {
        let rows = align_lines("a\nb\n", "a\nnew\nb\n");
        let patch = build_hunk_patch("f", &rows).unwrap();
        assert!(patch.ends_with("@@ -1,0 +2,1 @@\n+new\n"));
    }

    #[::core::prelude::v1::test]
    fn pure_deletion_points_after_previous_new_line() {
        let rows = align_lines("a\nold\nb\n", "a\nb\n");
        let patch = build_hunk_patch("f", &rows).unwrap();
        assert!(patch.ends_with("@@ -2,1 +1,0 @@\n-old\n"));
    }

    #[::core::prelude::v1::test]
    fn two_runs_make_two_sections() {
        let rows = align_lines("a\nb\nc\nd\ne\n", "A\nb\nc\nd\nE\n");
        let patch = build_hunk_patch("f", &rows).unwrap();
        assert_eq!(patch.matches("@@ ").count(), 2);
    }

    #[::core::prelude::v1::test]
    fn unchanged_rows_give_no_patch() {
        let rows = align_lines("a\n", "a\n");
        assert!(build_hunk_patch("f", &rows).is_none());
    }

    #[::core::prelude::v1::test]
    fn only_working_copy_titles_allow_actions() {
        assert!(is_working_copy_title("src/a.rs  HEAD \u{2194} working copy"));
        assert!(!is_working_copy_title("src/a.rs  1a2b3c4"));
        assert_eq!(path_from_title("src/a.rs  HEAD \u{2194} working copy"), "src/a.rs");
    }
}
