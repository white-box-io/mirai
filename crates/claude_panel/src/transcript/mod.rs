//! Finds the log file a CLI keeps for a terminal thread (Claude Code jsonl, Codex rollout).

mod codex_find;

use std::path::PathBuf;

use crate::terminal_threads::{self, TerminalThread};

/// None when the CLI keeps no readable log, or its file is not there (yet).
pub fn log_file_for(thread: &TerminalThread) -> Option<PathBuf> {
    match thread.cli.as_str() {
        "Claude" => thread.claude_session.as_deref().and_then(codex_find::claude_log_for_session),
        "Codex" => codex_log_file(thread),
        _ => None,
    }
}

fn codex_log_file(thread: &TerminalThread) -> Option<PathBuf> {
    if let Some(session) = thread.codex_session.as_deref() {
        return codex_find::rollout_for_session(session);
    }
    let (session, path) = codex_find::find_rollout(&thread.folder, thread.created_ms)?;
    terminal_threads::set_sessions(&thread.id, None, Some(session), None);
    Some(path)
}
