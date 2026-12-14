//! `git diff` / `git show` to one block per file: path, hunk headers, changed lines, +/- counts.
//! Ported from RTK `git_cmd.rs::compact_diff`.

use super::hunk::{HunkHeader, parse_hunk_header};
use crate::detect::CommandInfo;

const MAX_CHANGE_LINES: usize = 400;
const MAX_LINES_PER_HUNK: usize = 100;
const MAX_LEADING_CONTEXT: usize = 3;
const MAX_PREAMBLE_LINES: usize = 12;

pub fn filter(output: &str, _command: &CommandInfo) -> Option<String> {
    if !output.lines().any(|line| line.starts_with("diff --")) {
        return None;
    }
    Some(compact_diff(output, MAX_CHANGE_LINES))
}

#[derive(Default)]
struct DiffState {
    result: Vec<String>,
    current_file: String,
    added: usize,
    removed: usize,
    hunk: Option<HunkHeader>,
    hunk_shown: usize,
    skipped_additions: usize,
    skipped_deletions: usize,
    leading_context: Vec<String>,
    leading_context_total: usize,
    truncated: bool,
}

pub fn compact_diff(diff: &str, max_lines: usize) -> String {
    let leading_context_cap = max_lines / 10;
    let mut state = DiffState::default();
    let mut preamble: Vec<&str> = Vec::new();

    for line in diff.lines() {
        if line.starts_with("diff --") {
            start_file(&mut state, line, leading_context_cap);
        } else if state.current_file.is_empty() {
            if preamble.len() < MAX_PREAMBLE_LINES && !line.trim().is_empty() {
                preamble.push(line);
            }
        } else if let Some(header) = parse_hunk_header(line) {
            start_hunk(&mut state, header, line, leading_context_cap);
        } else if state.hunk.is_some() {
            handle_hunk_line(&mut state, line, leading_context_cap);
        } else {
            note_file_status(&mut state, line);
        }
        if state.result.len().saturating_sub(state.leading_context_total) >= max_lines {
            state.result.push("\n... (more changes truncated)".to_string());
            state.truncated = true;
            break;
        }
    }
    finish(&mut state, leading_context_cap);

    let mut lines: Vec<String> = preamble.iter().map(|line| line.to_string()).collect();
    lines.extend(state.result);
    lines.join("\n")
}

fn finish(state: &mut DiffState, cap: usize) {
    flush_leading_context(state, cap);
    flush_skipped_note(state);
    push_file_totals(state);
    if state.truncated {
        state.result.push("[diff truncated: run git diff on a single path for the rest]".to_string());
    }
}

fn start_file(state: &mut DiffState, line: &str, cap: usize) {
    flush_leading_context(state, cap);
    flush_skipped_note(state);
    push_file_totals(state);
    state.current_file = diff_header_path(line);
    state.result.push(format!("\n{}", state.current_file));
    state.added = 0;
    state.removed = 0;
    state.hunk = None;
    state.hunk_shown = 0;
}

fn start_hunk(state: &mut DiffState, header: HunkHeader, line: &str, cap: usize) {
    flush_leading_context(state, cap);
    flush_skipped_note(state);
    state.hunk = Some(header);
    state.hunk_shown = 0;
    state.result.push(line.to_string());
}

fn note_file_status(state: &mut DiffState, line: &str) {
    if line.starts_with("new file mode") {
        state.result.push("  (new file)".to_string());
    } else if line.starts_with("deleted file mode") {
        state.result.push("  (deleted)".to_string());
    } else if let Some(source) = line.strip_prefix("rename from ") {
        state.result.push(format!("  (renamed from {source})"));
    } else if line.starts_with("Binary files") || line.starts_with("GIT binary patch") {
        state.result.push(format!("  {line}"));
    }
}

fn handle_hunk_line(state: &mut DiffState, line: &str, cap: usize) {
    let Some(header) = state.hunk.as_mut() else {
        return;
    };
    if header.exhausted() {
        state.hunk = None;
        return;
    }
    if line.starts_with('\\') {
        return;
    }
    let width = header.prefix_width.min(line.len());
    let markers = &line.as_bytes()[..width];
    let is_add = markers.contains(&b'+');
    let is_del = markers.contains(&b'-');
    header.consume(markers);
    let hunk_done = header.exhausted();

    if is_add || is_del {
        record_change(state, line, is_add, is_del, cap);
    } else {
        record_context(state, line, cap);
    }
    if hunk_done {
        state.hunk = None;
        flush_leading_context(state, cap);
    }
}

fn record_change(state: &mut DiffState, line: &str, is_add: bool, is_del: bool, cap: usize) {
    if is_add {
        state.added += 1;
    }
    if is_del {
        state.removed += 1;
    }
    if state.hunk_shown < MAX_LINES_PER_HUNK {
        flush_leading_context(state, cap);
        state.result.push(line.to_string());
        state.hunk_shown += 1;
    } else if is_del {
        state.skipped_deletions += 1;
    } else {
        state.skipped_additions += 1;
    }
    state.leading_context.clear();
}

fn record_context(state: &mut DiffState, line: &str, cap: usize) {
    if state.hunk_shown > 0 {
        if state.hunk_shown < MAX_LINES_PER_HUNK {
            state.result.push(line.to_string());
            state.hunk_shown += 1;
        }
    } else if state.leading_context_total < cap {
        if state.leading_context.len() == MAX_LEADING_CONTEXT {
            state.leading_context.remove(0);
        }
        state.leading_context.push(line.to_string());
    }
}

fn flush_leading_context(state: &mut DiffState, cap: usize) {
    let room = cap.saturating_sub(state.leading_context_total);
    let keep = state.leading_context.len().min(room);
    let skip = state.leading_context.len() - keep;
    state.result.extend(state.leading_context.drain(..).skip(skip));
    state.leading_context_total += keep;
}

fn flush_skipped_note(state: &mut DiffState) {
    if let Some(note) = skipped_note(state.skipped_deletions, state.skipped_additions) {
        state.result.push(note);
        state.truncated = true;
        state.skipped_deletions = 0;
        state.skipped_additions = 0;
    }
}

fn push_file_totals(state: &mut DiffState) {
    if !state.current_file.is_empty() && (state.added > 0 || state.removed > 0) {
        state.result.push(format!("  +{} -{}", state.added, state.removed));
    }
}

fn skipped_note(deletions: usize, additions: usize) -> Option<String> {
    let count = |amount: usize, noun: &str| {
        if amount == 1 { format!("{amount} {noun}") } else { format!("{amount} {noun}s") }
    };
    match (deletions, additions) {
        (0, 0) => None,
        (0, added) => Some(format!("  ... ({} truncated)", count(added, "addition"))),
        (removed, 0) => Some(format!("  ... ({} truncated)", count(removed, "deletion"))),
        (removed, added) => Some(format!(
            "  ... ({}, {} truncated)",
            count(removed, "deletion"),
            count(added, "addition")
        )),
    }
}

/// The path from `diff --git a/x b/x`. A rename names two paths; the second one is returned.
fn diff_header_path(line: &str) -> String {
    let Some(rest) = line.splitn(3, ' ').nth(2) else {
        return "unknown".to_string();
    };
    if let Some(path) = same_path_twice(rest) {
        return path;
    }
    match rest.rsplit_once(" b/") {
        Some((_, destination)) => destination.trim_matches('"').to_string(),
        None => rest.trim_matches('"').to_string(),
    }
}

/// Both halves of the header name the same path unless the file was renamed.
fn same_path_twice(rest: &str) -> Option<String> {
    if rest.len().is_multiple_of(2) {
        return None;
    }
    let middle = rest.len() / 2;
    if rest.as_bytes().get(middle) != Some(&b' ') {
        return None;
    }
    let (left, right) = (rest.get(..middle)?, rest.get(middle + 1..)?);
    let left_path = left.split_once('/')?.1;
    let right_path = right.split_once('/')?.1;
    (left_path == right_path).then(|| right_path.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "diff --git a/src/lib.rs b/src/lib.rs\nindex 111..222 100644\n--- a/src/lib.rs\n+++ b/src/lib.rs\n@@ -1,4 +1,4 @@ fn main\n fn a() {}\n-let old = 1;\n+let new = 2;\n fn b() {}\n fn c() {}\ndiff --git a/new.txt b/new.txt\nnew file mode 100644\nindex 000..333\n--- /dev/null\n+++ b/new.txt\n@@ -0,0 +1,2 @@\n+one\n+two\n";

    #[::core::prelude::v1::test]
    fn groups_changes_per_file() {
        let text = compact_diff(SAMPLE, 400);
        assert!(text.contains("\nsrc/lib.rs\n@@ -1,4 +1,4 @@ fn main"));
        assert!(text.contains("-let old = 1;"));
        assert!(text.contains("+let new = 2;"));
        assert!(text.contains("  +1 -1"));
        assert!(text.contains("\nnew.txt\n  (new file)"));
        assert!(text.contains("  +2 -0"));
        assert!(!text.contains("index 111"));
    }

    #[::core::prelude::v1::test]
    fn rename_uses_destination_path() {
        assert_eq!(diff_header_path("diff --git a/old.rs b/new.rs"), "new.rs");
        assert_eq!(diff_header_path("diff --git a/x/y.rs b/x/y.rs"), "x/y.rs");
    }

    #[::core::prelude::v1::test]
    fn show_keeps_commit_header() {
        let output = format!("commit abc123\nAuthor: A <a@b.c>\n\n    message\n\n{SAMPLE}");
        let text = filter(&output, &CommandInfo::default()).unwrap();
        assert!(text.starts_with("commit abc123\nAuthor: A <a@b.c>\n    message"));
    }

    #[::core::prelude::v1::test]
    fn long_hunks_are_cut_with_a_note() {
        let mut diff = String::from("diff --git a/f b/f\n@@ -0,0 +1,300 @@\n");
        for number in 0..300 {
            diff.push_str(&format!("+line {number}\n"));
        }
        let text = compact_diff(&diff, 1000);
        assert!(text.contains("200 additions truncated"));
        assert!(text.contains("[diff truncated"));
    }

    #[::core::prelude::v1::test]
    fn no_diff_means_no_filter() {
        assert!(filter(" src/a.rs | 2 +-\n 1 file changed", &CommandInfo::default()).is_none());
    }
}
