//! Text files attached again in a later message go out as a diff, or as "unchanged", instead of in full.

use agent::attachments::{Attachment, AttachmentKind};
use context::{DeltaTracker, Sent};
use std::path::Path;

pub(crate) struct Applied {
    pub attachments: Vec<Attachment>,
    pub notes: String,
}

pub(crate) fn apply(tracker: &mut DeltaTracker, thread_id: &str, cwd: &str, attachments: Vec<Attachment>) -> Applied {
    let mut kept = Vec::new();
    let mut notes = Vec::new();
    for attachment in attachments {
        let text = match attachment.kind {
            AttachmentKind::Text => std::fs::read_to_string(&attachment.path).ok(),
            AttachmentKind::Image { .. } => None,
        };
        let Some(text) = text else {
            kept.push(attachment);
            continue;
        };
        let shown_path = display_path(&attachment.path, cwd);
        let sent = tracker.prepare(thread_id, &attachment.path.to_string_lossy(), &text);
        match note_for(&shown_path, &sent) {
            Some(note) => notes.push(note),
            None => kept.push(attachment),
        }
    }
    Applied { attachments: kept, notes: notes.join("\n\n") }
}

fn display_path(path: &Path, cwd: &str) -> String {
    let shown = path.strip_prefix(cwd).unwrap_or(path);
    shown.to_string_lossy().replace('\\', "/")
}

/// `None` = send the file in full.
pub(crate) fn note_for(path: &str, sent: &Sent) -> Option<String> {
    match sent {
        Sent::Full(_) => None,
        Sent::Unchanged => Some(format!("(unchanged since last message: {path})")),
        Sent::Diff(diff) => Some(format!("Changes in {path} since last message:\n```diff\n{}\n```", with_path_headers(diff, path).trim_end())),
    }
}

/// Drops the `---`/`+++` lines and turns `@@ -a,b +c,d @@` into `@@ path:c @@` (c = first line in the current file).
fn with_path_headers(diff: &str, path: &str) -> String {
    let lines: Vec<String> = diff
        .lines()
        .filter(|line| !line.starts_with("--- ") && !line.starts_with("+++ "))
        .map(|line| match new_start_line(line) {
            Some(start) => format!("@@ {path}:{start} @@"),
            None => line.to_string(),
        })
        .collect();
    lines.join("\n")
}

fn new_start_line(hunk_header: &str) -> Option<usize> {
    let after_plus = hunk_header.strip_prefix("@@ ")?.split(" +").nth(1)?;
    after_plus.split([',', ' ']).next()?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_file_has_no_note() {
        assert_eq!(note_for("a.rs", &Sent::Full("x".into())), None);
    }

    #[test]
    fn unchanged_file_says_so() {
        assert_eq!(note_for("src/a.rs", &Sent::Unchanged).unwrap(), "(unchanged since last message: src/a.rs)");
    }

    #[test]
    fn diff_goes_in_a_diff_block() {
        let note = note_for("a.rs", &Sent::Diff("-old\n+new\n".into())).unwrap();
        assert_eq!(note, "Changes in a.rs since last message:\n```diff\n-old\n+new\n```");
    }

    #[test]
    fn hunk_headers_name_path_and_line() {
        let diff = "--- previous\n+++ current\n@@ -98,7 +98,7 @@\n context\n-old\n+new\n";
        assert_eq!(with_path_headers(diff, "src/a.rs"), "@@ src/a.rs:98 @@\n context\n-old\n+new");
    }

    #[test]
    fn display_path_is_relative_with_slashes() {
        assert_eq!(display_path(Path::new("C:/p/src/a.rs"), "C:/p"), "src/a.rs");
    }
}
