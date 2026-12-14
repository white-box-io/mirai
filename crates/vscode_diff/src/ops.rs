// Mirai adapter for the ported diff; not from rscode.
//! Line changes between two texts in the shape Mirai's diff views use: 0-based line ranges over
//! `text.split_inclusive('\n')`, plus the changed parts inside each line as byte ranges.

use std::ops::Range;

use crate::{compute_diff, DiffOptions, LineRangeMapping};

/// Lines without a line break at the end of the text carry this, so "b" and "b\n" differ like
/// any other edit to that line. It is cut off again before any column leaves this module.
const NO_EOL: &str = "\u{1}mirai-no-eol";

/// How long one diff may take before it settles for a coarser answer.
const TIME_LIMIT_MS: u64 = 2000;

/// One block of changed lines.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineChange {
    /// Lines of the old text, 0-based, end exclusive. Empty for an insertion.
    pub old: Range<usize>,
    /// Lines of the new text, 0-based, end exclusive. Empty for a deletion.
    pub new: Range<usize>,
    /// Changed parts inside old lines: (line index, byte range in the line without its line break).
    pub old_parts: Vec<(usize, Range<usize>)>,
    /// Changed parts inside new lines, the same way.
    pub new_parts: Vec<(usize, Range<usize>)>,
}

/// Every changed block between `old` and `new`, top to bottom. Touching blocks are joined.
pub fn line_changes(old: &str, new: &str) -> Vec<LineChange> {
    if old == new {
        return Vec::new();
    }
    let (old_lines, new_lines) = (diff_lines(old), diff_lines(new));
    if old_lines.is_empty() || new_lines.is_empty() {
        return vec![LineChange { old: 0..old_lines.len(), new: 0..new_lines.len(), old_parts: Vec::new(), new_parts: Vec::new() }];
    }
    let options = DiffOptions { ignore_trim_whitespace: false, max_computation_time_ms: TIME_LIMIT_MS, compute_moves: false, extend_to_subwords: false };
    let diff = compute_diff(&old_lines, &new_lines, options);
    let mut changes: Vec<LineChange> = Vec::new();
    for mapping in &diff.changes {
        let change = convert(mapping, &old_lines, &new_lines);
        match changes.last_mut() {
            Some(last) if last.old.end == change.old.start && last.new.end == change.new.start => {
                last.old.end = change.old.end;
                last.new.end = change.new.end;
                last.old_parts.extend(change.old_parts);
                last.new_parts.extend(change.new_parts);
            }
            _ => changes.push(change),
        }
    }
    changes
}

/// The text's lines without their `\n` (a `\r` stays, so line-break changes show), with the marker on
/// a last line that has no line break.
fn diff_lines(text: &str) -> Vec<String> {
    text.split_inclusive('\n').map(|line| match line.strip_suffix('\n') {
        Some(body) => body.to_string(),
        None => format!("{line}{NO_EOL}"),
    })
    .collect()
}

/// The line as a view shows it: no `\r`, no marker.
fn visible(line: &str) -> &str {
    line.strip_suffix(NO_EOL).unwrap_or(line).trim_end_matches('\r')
}

fn convert(mapping: &LineRangeMapping, old_lines: &[String], new_lines: &[String]) -> LineChange {
    let old = mapping.original.start - 1..mapping.original.end - 1;
    let new = mapping.modified.start - 1..mapping.modified.end - 1;
    let (mut old_parts, mut new_parts) = (Vec::new(), Vec::new());
    for inner in mapping.inner_changes.iter().flatten() {
        add_parts(&mut old_parts, &inner.original, old_lines, &old);
        add_parts(&mut new_parts, &inner.modified, new_lines, &new);
    }
    LineChange { old, new, old_parts, new_parts }
}

/// Split a 1-based (line, char column) range into per-line byte ranges inside `block`, dropping empty ones.
fn add_parts(parts: &mut Vec<(usize, Range<usize>)>, range: &crate::Range, lines: &[String], block: &Range<usize>) {
    for line_number in range.start.line..=range.end.line {
        let index = line_number - 1;
        let Some(line) = lines.get(index) else { continue };
        if !block.contains(&index) {
            continue;
        }
        let text = visible(line);
        let chars = text.chars().count();
        let from = if line_number == range.start.line { range.start.column - 1 } else { 0 };
        let to = if line_number == range.end.line { range.end.column - 1 } else { chars };
        let (from, to) = (from.min(chars), to.min(chars));
        if from >= to {
            continue;
        }
        let bytes = |column: usize| text.char_indices().nth(column).map_or(text.len(), |(offset, _)| offset);
        let part = bytes(from)..bytes(to);
        match parts.last_mut() {
            Some((last_index, last)) if *last_index == index && last.end >= part.start => last.end = last.end.max(part.end),
            _ => parts.push((index, part)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blocks(old: &str, new: &str) -> Vec<(Range<usize>, Range<usize>)> {
        line_changes(old, new).into_iter().map(|change| (change.old, change.new)).collect()
    }

    #[test]
    fn equal_texts_have_no_changes() {
        assert!(line_changes("a\nb\n", "a\nb\n").is_empty());
        assert!(line_changes("", "").is_empty());
    }

    #[test]
    fn finds_a_changed_line_and_an_added_one() {
        assert_eq!(blocks("one\ntwo\nthree\nfour\nfive\n", "one\nTWO\nthree\nfour\nfive\nsix\n"), vec![(1..2, 1..2), (5..5, 5..6)]);
    }

    #[test]
    fn empty_sides_are_one_block() {
        assert_eq!(blocks("", "x\ny\n"), vec![(0..0, 0..2)]);
        assert_eq!(blocks("a\nb\n", ""), vec![(0..2, 0..0)]);
    }

    #[test]
    fn a_missing_last_line_break_is_a_change_to_that_line() {
        assert_eq!(blocks("a\nb", "a\nb\n"), vec![(1..2, 1..2)]);
        assert_eq!(blocks("a\nb\n", "a\nb"), vec![(1..2, 1..2)]);
    }

    #[test]
    fn a_line_break_style_change_shows() {
        assert_eq!(blocks("a\r\nb\r\n", "a\r\nb\n"), vec![(1..2, 1..2)]);
    }

    #[test]
    fn parts_mark_the_changed_words() {
        let changes = line_changes("let x = 1;\n", "let x = 42;\n");
        assert_eq!(changes.len(), 1);
        let old: Vec<&str> = changes[0].old_parts.iter().map(|(_, range)| &"let x = 1;"[range.clone()]).collect();
        let new: Vec<&str> = changes[0].new_parts.iter().map(|(_, range)| &"let x = 42;"[range.clone()]).collect();
        assert_eq!((old.concat(), new.concat()), ("1".to_string(), "42".to_string()));
    }

    #[test]
    fn parts_are_byte_ranges_with_wide_characters() {
        let changes = line_changes("héllo wörld\n", "héllo world\n");
        let (index, range) = changes[0].new_parts[0].clone();
        assert_eq!(index, 0);
        assert_eq!(&"héllo world"[range.clone()], "o");
        let (_, old_range) = changes[0].old_parts[0].clone();
        assert_eq!(&"héllo wörld"[old_range], "ö");
    }

    #[test]
    fn the_marker_never_shows_in_parts() {
        let changes = line_changes("a\nb", "a\nb\n");
        assert!(changes[0].old_parts.iter().all(|(_, range)| range.end <= 1));
        assert!(changes[0].new_parts.iter().all(|(_, range)| range.end <= 1));
    }
}
