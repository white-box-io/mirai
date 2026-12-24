//! Builds a zero-context patch from the aligned rows of a diff, for `git apply` (see `git_patch`).

use office::side_by_side::{RowKind, SideRow};

/// A patch over the whole file that holds only the chosen lines: `chosen_new` are 0-based lines of `new_text` to add,
/// `chosen_old` 0-based lines of `old_text` to remove. Other removed lines stay as context and other added lines are
/// left out. Every line keeps its own ending; added lines take the old side's ending style (the index's, when
/// staging). None when nothing chosen is a change.
pub fn patch_for_lines(path: &str, old_text: &str, new_text: &str, chosen_new: &[usize], chosen_old: &[usize]) -> Option<String> {
    let old_raw: Vec<&str> = old_text.split_inclusive('\n').collect();
    let new_raw: Vec<&str> = new_text.split_inclusive('\n').collect();
    let old_uses_crlf = old_text.contains("\r\n");
    let (mut body, mut old_count, mut new_count, mut changes) = (String::new(), 0, 0, 0);
    let push = |body: &mut String, mark: char, raw: &str| {
        body.push(mark);
        body.push_str(raw);
        if !raw.ends_with('\n') {
            body.push_str("\n\\ No newline at end of file\n");
        }
    };
    let added_line = |index: usize| -> String {
        let text = new_raw[index].trim_end_matches(['\r', '\n']);
        match (new_raw[index].ends_with('\n'), old_uses_crlf) {
            (false, _) => text.to_string(),
            (true, true) => format!("{text}\r\n"),
            (true, false) => format!("{text}\n"),
        }
    };
    for row in office::side_by_side::align_lines(old_text, new_text) {
        let old_index = row.left.as_ref().map(|line| line.number - 1);
        let new_index = row.right.as_ref().map(|line| line.number - 1);
        if row.kind == RowKind::Same {
            if let Some(index) = old_index {
                push(&mut body, ' ', old_raw[index]);
                old_count += 1;
                new_count += 1;
            }
            continue;
        }
        if let Some(index) = old_index {
            if chosen_old.contains(&index) {
                push(&mut body, '-', old_raw[index]);
                old_count += 1;
                changes += 1;
            } else {
                push(&mut body, ' ', old_raw[index]);
                old_count += 1;
                new_count += 1;
            }
        }
        if let Some(index) = new_index.filter(|index| chosen_new.contains(index)) {
            push(&mut body, '+', &added_line(index));
            new_count += 1;
            changes += 1;
        }
    }
    if changes == 0 {
        return None;
    }
    let range = |count: usize| if count == 0 { "0,0".to_string() } else { format!("1,{count}") };
    Some(format!("diff --git a/{path} b/{path}\n--- a/{path}\n+++ b/{path}\n@@ -{} +{} @@\n{body}", range(old_count), range(new_count)))
}

/// A patch with one section per run of changed rows. None when the rows hold no change.
pub fn build_hunk_patch(path: &str, rows: &[SideRow]) -> Option<String> {
    let sections: Vec<String> = changed_runs(rows).into_iter().map(|(start, end)| run_section(rows, start, end)).collect();
    if sections.is_empty() {
        return None;
    }
    Some(format!("diff --git a/{path} b/{path}\n--- a/{path}\n+++ b/{path}\n{}", sections.concat()))
}

/// Half-open ranges of consecutive rows that are not `Same`.
pub fn changed_runs(rows: &[SideRow]) -> Vec<(usize, usize)> {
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
    fn selects_added_and_removed_lines() {
        let added = patch_for_lines("f", "a\nb\n", "a\nx\ny\nb\n", &[1], &[]).unwrap();
        assert!(added.contains("+x\n"));
        assert!(!added.contains("+y\n"));
        let removed = patch_for_lines("f", "a\nx\nb\n", "a\nb\n", &[], &[1]).unwrap();
        assert!(removed.contains("-x\n"));
    }

    #[::core::prelude::v1::test]
    fn handles_mixed_crlf_and_no_final_newline() {
        let mixed = patch_for_lines("f", "a\r\nx\r\nb\r\n", "a\r\ny\r\nb\r\n", &[1], &[1]).unwrap();
        assert!(mixed.contains("-x\r\n+y\r\n"));
        let final_line = patch_for_lines("f", "a\nb", "a\nx", &[1], &[]).unwrap();
        assert!(final_line.contains("\\ No newline at end of file"));
        assert!(patch_for_lines("f", "a\n", "a\nx\n", &[], &[]).is_none());
    }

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
}
