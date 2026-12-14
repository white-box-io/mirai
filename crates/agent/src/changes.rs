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
    let diff = similar::TextDiff::from_lines(old_text, new_text);
    let mut change = FileChange { path, added: 0, removed: 0, lines: Vec::new(), from_disk: false };
    for group in diff.grouped_ops(CONTEXT_LINES) {
        change.lines.push((DiffLineKind::Hunk, "···".into()));
        for operation in group {
            for line in diff.iter_changes(&operation) {
                let kind = match line.tag() {
                    similar::ChangeTag::Insert => {
                        change.added += 1;
                        DiffLineKind::Added
                    }
                    similar::ChangeTag::Delete => {
                        change.removed += 1;
                        DiffLineKind::Removed
                    }
                    similar::ChangeTag::Equal => DiffLineKind::Context,
                };
                push_capped(&mut change.lines, kind, line.value().trim_end_matches(['\n', '\r']));
            }
        }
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
