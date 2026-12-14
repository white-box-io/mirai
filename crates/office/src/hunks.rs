//! Hunks between a file's text before a turn and now, and reverting single hunks. Pure text, no disk, no server.

use similar::{DiffOp, TextDiff};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hunk {
    /// Lines the file had before (empty for an added block).
    pub old_lines: Vec<String>,
    /// Lines the file has now (empty for a removed block).
    pub new_lines: Vec<String>,
    /// First line of the block now, counting from 1. For a pure removal: the line after the gap.
    pub new_start: usize,
}

impl Hunk {
    /// "12-18", "12", or "12 (removed)".
    pub fn line_label(&self) -> String {
        match self.new_lines.len() {
            0 => format!("{} (removed)", self.new_start),
            1 => self.new_start.to_string(),
            count => format!("{}-{}", self.new_start, self.new_start + count - 1),
        }
    }

    /// Same change, so an accepted hunk stays accepted after the list is rebuilt.
    pub fn same_change(&self, other: &Hunk) -> bool {
        self.old_lines == other.old_lines && self.new_lines == other.new_lines
    }
}

/// One group of changed lines: where it sits in the old text and in the new text.
struct Group {
    old_start: usize,
    old_end: usize,
    new_start: usize,
    new_end: usize,
}

fn groups_between(diff: &TextDiff<'_, '_, '_, str>) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for operation in diff.ops() {
        if matches!(operation, DiffOp::Equal { .. }) {
            continue;
        }
        let (old_start, old_end) = (operation.old_range().start, operation.old_range().end);
        let (new_start, new_end) = (operation.new_range().start, operation.new_range().end);
        match groups.last_mut() {
            Some(last) if last.old_end == old_start && last.new_end == new_start => {
                last.old_end = old_end;
                last.new_end = new_end;
            }
            _ => groups.push(Group { old_start, old_end, new_start, new_end }),
        }
    }
    groups
}

fn lines_of(text: &str) -> Vec<&str> {
    text.split_inclusive('\n').collect()
}

fn owned(lines: &[&str]) -> Vec<String> {
    lines.iter().map(|line| line.trim_end_matches(['\n', '\r']).to_string()).collect()
}

/// Every changed block between `before` and `now`, top to bottom.
pub fn hunks_between(before: &str, now: &str) -> Vec<Hunk> {
    let diff = TextDiff::from_lines(before, now);
    let (old_lines, new_lines) = (lines_of(before), lines_of(now));
    groups_between(&diff)
        .iter()
        .map(|group| Hunk { old_lines: owned(&old_lines[group.old_start..group.old_end]), new_lines: owned(&new_lines[group.new_start..group.new_end]), new_start: group.new_start + 1 })
        .collect()
}

/// `now` with the hunks at `rejected` (indexes into `hunks_between(before, now)`) put back to how `before` had them.
pub fn revert_hunks(before: &str, now: &str, rejected: &[usize]) -> String {
    let diff = TextDiff::from_lines(before, now);
    let (old_lines, new_lines) = (lines_of(before), lines_of(now));
    let mut result = String::new();
    let mut position = 0;
    for (index, group) in groups_between(&diff).iter().enumerate() {
        new_lines[position..group.new_start].iter().for_each(|line| result.push_str(line));
        let kept = if rejected.contains(&index) { &old_lines[group.old_start..group.old_end] } else { &new_lines[group.new_start..group.new_end] };
        kept.iter().for_each(|line| result.push_str(line));
        position = group.new_end;
    }
    new_lines[position..].iter().for_each(|line| result.push_str(line));
    result
}

/// What the file should hold after rejecting `rejected`: `now` is None when the file is missing on disk.
/// None back = the file should not exist (a file the turn created, fully rejected, or a deleted file left deleted).
/// `before_existed` comes from the checkpoint (not from empty text): an empty file that existed comes back empty.
pub fn reverted_file(before: &str, before_existed: bool, now: Option<&str>, rejected: &[usize]) -> Option<String> {
    let result = revert_hunks(before, now.unwrap_or(""), rejected);
    match now {
        None if rejected.is_empty() => None,
        _ if !before_existed && result.is_empty() => None,
        _ => Some(result),
    }
}

/// One rejected hunk, ready for the feedback message.
pub struct Rejection {
    pub path: String,
    pub line_label: String,
}

/// "I rejected these changes: ..." for the thread, with the optional note; None when nothing was rejected.
pub fn feedback_message(rejections: &[Rejection], note: &str) -> Option<String> {
    if rejections.is_empty() {
        return None;
    }
    let lines: Vec<String> = rejections.iter().map(|rejection| format!("- {}:{}", rejection.path, rejection.line_label)).collect();
    let mut message = format!("I rejected these changes (already reverted in the files):\n{}", lines.join("\n"));
    if !note.trim().is_empty() {
        message.push_str(&format!("\n\nNote: {}", note.trim()));
    }
    Some(message)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BEFORE: &str = "one\ntwo\nthree\nfour\nfive\nsix\nseven\n";
    const NOW: &str = "one\nTWO\nthree\nfour\nfive\nsix\nseven\neight\n";

    #[test]
    fn finds_each_block_with_its_new_line_numbers() {
        let hunks = hunks_between(BEFORE, NOW);
        assert_eq!(hunks.len(), 2);
        assert_eq!((hunks[0].old_lines.clone(), hunks[0].new_lines.clone(), hunks[0].new_start), (vec!["two".to_string()], vec!["TWO".to_string()], 2));
        assert_eq!(hunks[1].new_lines, vec!["eight".to_string()]);
        assert_eq!(hunks[1].line_label(), "8");
    }

    #[test]
    fn rejecting_one_hunk_keeps_the_other() {
        assert_eq!(revert_hunks(BEFORE, NOW, &[0]), "one\ntwo\nthree\nfour\nfive\nsix\nseven\neight\n");
        assert_eq!(revert_hunks(BEFORE, NOW, &[1]), "one\nTWO\nthree\nfour\nfive\nsix\nseven\n");
    }

    #[test]
    fn rejecting_all_gives_the_old_text_and_none_gives_the_new() {
        assert_eq!(revert_hunks(BEFORE, NOW, &[0, 1]), BEFORE);
        assert_eq!(revert_hunks(BEFORE, NOW, &[]), NOW);
    }

    #[test]
    fn a_removed_block_comes_back_and_is_labelled() {
        let before = "a\nb\nc\n";
        let now = "a\nc\n";
        let hunks = hunks_between(before, now);
        assert_eq!(hunks[0].line_label(), "2 (removed)");
        assert_eq!(revert_hunks(before, now, &[0]), before);
    }

    #[test]
    fn a_new_file_rejected_becomes_empty() {
        assert_eq!(revert_hunks("", "x\ny\n", &[0]), "");
    }

    #[test]
    fn rejecting_a_created_file_deletes_it() {
        assert_eq!(reverted_file("", false, Some("x\ny\n"), &[0]), None);
        assert_eq!(reverted_file("", false, Some("x\ny\n"), &[]), Some("x\ny\n".to_string()));
    }

    #[test]
    fn rejecting_a_filled_empty_file_that_existed_restores_it_empty() {
        assert_eq!(reverted_file("", true, Some("x\n"), &[0]), Some(String::new()));
    }

    #[test]
    fn rejecting_a_deleted_file_recreates_it_from_the_checkpoint() {
        assert_eq!(hunks_between("a\nb\n", "").len(), 1);
        assert_eq!(reverted_file("a\nb\n", true, None, &[0]), Some("a\nb\n".to_string()));
        assert_eq!(reverted_file("a\nb\n", true, None, &[]), None);
    }

    #[test]
    fn a_partly_rejected_file_is_kept() {
        assert_eq!(reverted_file(BEFORE, true, Some(NOW), &[0]).as_deref(), Some("one\ntwo\nthree\nfour\nfive\nsix\nseven\neight\n"));
    }

    #[test]
    fn unchanged_text_has_no_hunks() {
        assert!(hunks_between(BEFORE, BEFORE).is_empty());
    }

    #[test]
    fn multi_line_block_label_is_a_range() {
        let hunks = hunks_between("a\n", "a\nb\nc\nd\n");
        assert_eq!(hunks[0].line_label(), "2-4");
    }

    #[test]
    fn feedback_lists_files_lines_and_notes() {
        let rejections = vec![Rejection { path: "src/a.php".into(), line_label: "2-4".into() }, Rejection { path: "src/b.php".into(), line_label: "9".into() }];
        let text = feedback_message(&rejections, "keep the old name").unwrap();
        assert!(text.starts_with("I rejected these changes"));
        assert!(text.contains("- src/a.php:2-4\n- src/b.php:9"));
        assert!(text.ends_with("Note: keep the old name"));
        assert!(!feedback_message(&rejections, "  ").unwrap().contains("Note:"));
        assert!(feedback_message(&[], "x").is_none());
    }
}
