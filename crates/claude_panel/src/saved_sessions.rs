//! The leader panel as it was at the last close: Chat or Terminal, and every terminal tab with its CLI,
//! account, project and (for Claude) session id. Saved to `~/.mirai/leader_sessions.json` on every change,
//! read once at start so Mirai reopens exactly where it was left.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
pub(crate) struct SavedPanel {
    #[serde(default)]
    pub showing_terminal: bool,
    #[serde(default)]
    pub active_tab: usize,
    #[serde(default)]
    pub tabs: Vec<SavedTab>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub(crate) struct SavedTab {
    pub number: usize,
    pub cli: String,
    #[serde(default)]
    pub account_id: Option<String>,
    #[serde(default)]
    pub project: Option<(String, String)>,
    /// Claude only: the id passed as `--session-id`, resumed with `--resume`.
    #[serde(default)]
    pub claude_session: Option<String>,
    /// Cline only: the id resumed with `--id`.
    #[serde(default)]
    pub cline_session: Option<String>,
    /// Codex only: the rollout session id, found after the first message.
    #[serde(default)]
    pub codex_session: Option<String>,
    /// The terminal thread this tab belongs to.
    #[serde(default)]
    pub thread_id: Option<String>,
    /// The tab lives in the thread area, not in the dock.
    #[serde(default)]
    pub in_thread_view: bool,
}

fn saved_file() -> PathBuf {
    paths::mirai_dir().join("leader_sessions.json")
}

pub(crate) fn load() -> SavedPanel {
    paths::safe_file::read_or_quarantine(&saved_file(), |text| serde_json::from_str(text).ok()).unwrap_or_default()
}

pub(crate) fn save(panel: &SavedPanel) {
    let Ok(text) = serde_json::to_string_pretty(panel) else { return };
    if let Err(error) = paths::safe_file::atomic_write(&saved_file(), text.as_bytes()) {
        eprintln!("could not save leader sessions: {error}");
    }
}

/// Claude keeps a session's transcript as `<id>.jsonl` in one folder per project under `~/.claude/projects`.
/// A session that never got a message has none and cannot be resumed.
pub(crate) fn claude_session_exists(session_id: &str) -> bool {
    let Ok(project_folders) = std::fs::read_dir(paths::home_dir().join(".claude/projects")) else { return false };
    let file_name = format!("{session_id}.jsonl");
    project_folders.flatten().any(|folder| folder.path().join(&file_name).is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_or_empty_file_reads_as_default() {
        let panel: SavedPanel = serde_json::from_str("{}").unwrap();
        assert_eq!(panel, SavedPanel::default());
    }

    #[test]
    fn tab_round_trips() {
        let panel = SavedPanel {
            showing_terminal: true,
            active_tab: 1,
            tabs: vec![SavedTab { number: 3, cli: "Codex".into(), account_id: Some("codex-02".into()), project: Some(("F:/a".into(), "a".into())), claude_session: None, cline_session: None, codex_session: None, thread_id: None, in_thread_view: false }],
        };
        let text = serde_json::to_string(&panel).unwrap();
        assert_eq!(serde_json::from_str::<SavedPanel>(&text).unwrap(), panel);
    }
}
