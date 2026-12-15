//! File edits an agent made in a thread, as line diffs (+/−), from ACP diff content
//! (`oldText`/`newText`) or Codex unified diffs.

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DiffLineKind {
    Added,
    Removed,
    Context,
    Hunk,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FileChange {
    pub path: String,
    pub added: usize,
    pub removed: usize,
    pub lines: Vec<(DiffLineKind, String)>,
    /// Read from the file on disk (git or whole file), not sent by the agent. Replaced on each refresh.
    #[serde(default)]
    pub from_disk: bool,
}

/// Puts a fresh disk diff in place of the older one; never over a diff the agent sent.
pub fn record_from_disk(changes: &mut Vec<FileChange>, change: FileChange) {
    match changes.iter_mut().find(|existing| existing.path == change.path) {
        Some(existing) if existing.from_disk => *existing = change,
        Some(_) => {}
        None => changes.push(change),
    }
}

const CONTEXT_LINES: usize = 2;
const MAX_LINES_PER_FILE: usize = 400;

/// Diffs found in one tool call's `content` array.
pub fn changes_in_tool_content(content: &Value) -> Vec<FileChange> {
    let Some(items) = content.as_array() else { return Vec::new() };
    items
        .iter()
        .filter(|item| item.get("type").and_then(Value::as_str) == Some("diff"))
        .filter_map(|item| {
            // Kiro sends an empty placeholder diff before the real one.
            let path = item.get("path").and_then(Value::as_str).filter(|path| !path.is_empty())?.to_string();
            if let Some(unified) = item.get("unifiedDiff").and_then(Value::as_str) {
                return Some(from_unified(path, unified));
            }
            let old_text = item.get("oldText").and_then(Value::as_str).unwrap_or_default();
            let new_text = item.get("newText").and_then(Value::as_str).unwrap_or_default();
            Some(from_texts(path, old_text, new_text))
        })
        .collect()
}

fn from_texts(path: String, old_text: &str, new_text: &str) -> FileChange {
    let old_lines: Vec<&str> = old_text.split_inclusive('\n').collect();
    let new_lines: Vec<&str> = new_text.split_inclusive('\n').collect();
    let mut change = FileChange { path, added: 0, removed: 0, lines: Vec::new(), from_disk: false };
    let mut groups: Vec<Vec<vscode_diff::LineChange>> = Vec::new();
    for block in vscode_diff::line_changes(old_text, new_text) {
        match groups.last_mut().and_then(|group| group.last().map(|last| last.old.end).map(|end| (group, end))) {
            Some((group, end)) if block.old.start - end <= 2 * CONTEXT_LINES => group.push(block),
            _ => groups.push(vec![block]),
        }
    }
    let push_lines = |change: &mut FileChange, kind: DiffLineKind, lines: &[&str]| {
        for line in lines {
            match kind {
                DiffLineKind::Added => change.added += 1,
                DiffLineKind::Removed => change.removed += 1,
                _ => {}
            }
            push_capped(&mut change.lines, kind, line.trim_end_matches(['\n', '\r']));
        }
    };
    for group in &groups {
        let (Some(first), Some(last)) = (group.first(), group.last()) else { continue };
        change.lines.push((DiffLineKind::Hunk, "···".into()));
        push_lines(&mut change, DiffLineKind::Context, &old_lines[first.old.start.saturating_sub(CONTEXT_LINES)..first.old.start]);
        let mut equal_from: Option<usize> = None;
        for block in group {
            if let Some(from) = equal_from {
                push_lines(&mut change, DiffLineKind::Context, &old_lines[from..block.old.start]);
            }
            push_lines(&mut change, DiffLineKind::Removed, &old_lines[block.old.clone()]);
            push_lines(&mut change, DiffLineKind::Added, &new_lines[block.new.clone()]);
            equal_from = Some(block.old.end);
        }
        push_lines(&mut change, DiffLineKind::Context, &old_lines[last.old.end..(last.old.end + CONTEXT_LINES).min(old_lines.len())]);
    }
    change
}

fn from_unified(path: String, unified: &str) -> FileChange {
    let mut change = FileChange { path, added: 0, removed: 0, lines: Vec::new(), from_disk: false };
    for line in unified.lines() {
        if line.starts_with("+++") || line.starts_with("---") {
            continue;
        }
        let (kind, text) = match line.chars().next() {
            Some('+') => {
                change.added += 1;
                (DiffLineKind::Added, &line[1..])
            }
            Some('-') => {
                change.removed += 1;
                (DiffLineKind::Removed, &line[1..])
            }
            Some('@') => (DiffLineKind::Hunk, "···"),
            _ => (DiffLineKind::Context, line.strip_prefix(' ').unwrap_or(line)),
        };
        push_capped(&mut change.lines, kind, text);
    }
    change
}

/// Live diff of a file a worker touched without sending a diff: `git diff HEAD` when the file is in a
/// git repo, the whole file as added when it is new to git, else the whole file (no baseline known).
pub fn disk_change(path: &str) -> Option<FileChange> {
    let file = std::path::Path::new(path);
    let folder = file.parent()?;
    let git = |arguments: &[&str]| {
        let mut command = std::process::Command::new("git");
        command.arg("-C").arg(folder).args(arguments);
        crate::orchestration::hide_window(&mut command);
        command.output().ok()
    };
    let tracked = git(&["ls-files", "--error-unmatch", "--", path]).is_some_and(|output| output.status.success());
    if tracked {
        let output = git(&["diff", "--no-color", "HEAD", "--", path])?;
        let unified = String::from_utf8_lossy(&output.stdout);
        return (!unified.trim().is_empty()).then(|| FileChange { from_disk: true, ..from_unified(path.to_string(), &unified) });
    }
    let text = std::fs::read_to_string(file).ok()?;
    Some(FileChange { from_disk: true, ..from_texts(path.to_string(), "", &text) })
}

fn push_capped(lines: &mut Vec<(DiffLineKind, String)>, kind: DiffLineKind, text: &str) {
    if lines.len() < MAX_LINES_PER_FILE {
        lines.push((kind, text.to_string()));
    }
}

/// Add a change, merging with an earlier edit of the same file in this thread.
pub fn record(changes: &mut Vec<FileChange>, change: FileChange) {
    match changes.iter_mut().find(|existing| existing.path == change.path) {
        Some(existing) => {
            existing.added += change.added;
            existing.removed += change.removed;
            existing.lines.extend(change.lines);
            existing.lines.truncate(MAX_LINES_PER_FILE * 2);
        }
        None => changes.push(change),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(change: &FileChange) -> Vec<(DiffLineKind, &str)> {
        change.lines.iter().map(|(kind, text)| (*kind, text.as_str())).collect()
    }

    #[test]
    fn texts_become_hunks_with_two_lines_of_context() {
        let change = from_texts("a.txt".into(), "1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n", "1\n2\n3\n4\nFIVE\n6\n7\n8\n9\n10\n");
        assert_eq!((change.added, change.removed), (1, 1));
        use DiffLineKind::*;
        assert_eq!(kinds(&change), vec![(Hunk, "···"), (Context, "3"), (Context, "4"), (Removed, "5"), (Added, "FIVE"), (Context, "6"), (Context, "7")]);
    }

    #[test]
    fn nearby_changes_share_a_hunk_and_far_ones_do_not() {
        let old = "a\nb\nc\nd\ne\nf\ng\nh\ni\nj\nk\nl\n";
        let near = from_texts("x".into(), old, "A\nb\nc\nd\nE\nf\ng\nh\ni\nj\nk\nl\n");
        assert_eq!(near.lines.iter().filter(|(kind, _)| *kind == DiffLineKind::Hunk).count(), 1);
        let far = from_texts("x".into(), old, "A\nb\nc\nd\ne\nf\ng\nh\ni\nj\nk\nL\n");
        assert_eq!(far.lines.iter().filter(|(kind, _)| *kind == DiffLineKind::Hunk).count(), 2);
    }

    #[test]
    fn a_new_file_is_all_added() {
        let change = from_texts("n".into(), "", "x\ny\n");
        assert_eq!((change.added, change.removed), (2, 0));
        assert_eq!(change.lines.len(), 3);
    }
}
