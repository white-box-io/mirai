//! Cline leader sessions: finding the id Cline gave a new session (so the tab can resume it with `--id`),
//! and the launch options from `~/.mirai/leader_prefs.json`.
//!
//! Cline writes each session to `<data>/sessions/<startMillis>_<suffix>/<id>.json` once the first message is sent.
//! Mirai cannot pass its own id, so it looks for a session started in the tab's folder after the tab started.

use serde::Deserialize;
use std::path::{Path, PathBuf};

use crate::adapter::ClineOptions;

/// What Mirai reads from one Cline session file.
#[derive(Debug, Deserialize)]
struct SessionFile {
    session_id: String,
    #[serde(default)]
    cwd: String,
    #[serde(default)]
    model: Option<String>,
}

/// A Cline session that belongs to a tab.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FoundSession {
    pub id: String,
    pub model: Option<String>,
}

/// Cline's session folder: `CLINE_SESSION_DATA_DIR`, else `CLINE_DATA_DIR/sessions`, else `~/.cline/data/sessions`.
pub(crate) fn sessions_folder() -> PathBuf {
    if let Some(folder) = non_empty_env("CLINE_SESSION_DATA_DIR") {
        return PathBuf::from(folder);
    }
    if let Some(folder) = non_empty_env("CLINE_DATA_DIR") {
        return PathBuf::from(folder).join("sessions");
    }
    let home = std::env::var("USERPROFILE").unwrap_or_default();
    PathBuf::from(home).join(".cline").join("data").join("sessions")
}

fn non_empty_env(name: &str) -> Option<String> {
    std::env::var(name).ok().map(|value| value.trim().to_string()).filter(|value| !value.is_empty())
}

pub(crate) fn now_millis() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|elapsed| elapsed.as_millis() as u64).unwrap_or(0)
}

/// The session for a tab that started at `since_millis`: the first one in `working_folder` created after that
/// and not in `taken`. Tabs that started earlier (`earlier_starts`) pick first, one session each, so two tabs
/// in one folder never swap. Only folder names are listed; a file is read only for names newer than the oldest start.
pub(crate) fn find_new_session(folder: &Path, working_folder: &str, since_millis: u64, earlier_starts: &[u64], taken: &[String]) -> Option<FoundSession> {
    let oldest_start = earlier_starts.iter().copied().chain([since_millis]).min()?;
    let mut candidates: Vec<(u64, PathBuf)> = std::fs::read_dir(folder)
        .ok()?
        .filter_map(|entry| entry.ok())
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let started: u64 = name.split('_').next()?.parse().ok()?;
            (started >= oldest_start).then(|| (started, entry.path().join(format!("{name}.json"))))
        })
        .collect();
    candidates.sort_by_key(|(started, _)| *started);
    let wanted_folder = same_folder_key(working_folder);
    let mut free: Vec<(u64, FoundSession)> = candidates
        .into_iter()
        .filter_map(|(started, file)| {
            let session: SessionFile = serde_json::from_slice(&std::fs::read(&file).ok()?).ok()?;
            let fits = same_folder_key(&session.cwd) == wanted_folder && !taken.contains(&session.session_id);
            fits.then_some((started, FoundSession { id: session.session_id, model: session.model }))
        })
        .collect();
    let mut earlier_in_order = earlier_starts.to_vec();
    earlier_in_order.sort_unstable();
    for start in earlier_in_order {
        if let Some(position) = free.iter().position(|(started, _)| *started >= start) {
            free.remove(position);
        }
    }
    let position = free.iter().position(|(started, _)| *started >= since_millis)?;
    Some(free.remove(position).1)
}

/// True when Cline still has this session, so `--id` will not point at nothing.
pub(crate) fn session_exists(folder: &Path, session_id: &str) -> bool {
    folder.join(session_id).is_dir()
}

/// The model saved in one session's file.
pub(crate) fn session_model(folder: &Path, session_id: &str) -> Option<String> {
    let file = folder.join(session_id).join(format!("{session_id}.json"));
    serde_json::from_slice::<SessionFile>(&std::fs::read(file).ok()?).ok()?.model
}

pub(crate) fn same_folder_key(folder: &str) -> String {
    folder.replace('\\', "/").trim_end_matches('/').to_lowercase()
}

#[derive(Deserialize)]
struct LeaderPreferences {
    #[serde(default)]
    cline_thinking: Option<String>,
    #[serde(default)]
    cline_compaction: Option<String>,
    #[serde(default)]
    cline_auto_approve: Option<String>,
}

/// Cline launch options from `leader_prefs.json`; defaults for a missing file, a bad file or a missing value.
pub(crate) fn leader_options() -> ClineOptions {
    let path = paths::mirai_dir().join("leader_prefs.json");
    let saved = std::fs::read(&path).ok().and_then(|bytes| serde_json::from_slice::<LeaderPreferences>(&bytes).ok());
    let defaults = ClineOptions::default();
    let Some(saved) = saved else { return defaults };
    ClineOptions {
        thinking: saved.cline_thinking.unwrap_or(defaults.thinking),
        compaction: saved.cline_compaction.unwrap_or(defaults.compaction),
        auto_approve: saved.cline_auto_approve.unwrap_or(defaults.auto_approve),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_session(folder: &Path, name: &str, session_id: &str, cwd: &str) {
        let session_folder = folder.join(name);
        std::fs::create_dir_all(&session_folder).unwrap();
        let body = serde_json::json!({ "session_id": session_id, "cwd": cwd, "model": "cline-free/x" });
        std::fs::write(session_folder.join(format!("{name}.json")), body.to_string()).unwrap();
    }

    fn scratch(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("mirai-cline-sessions-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn picks_the_oldest_new_session_in_the_same_folder() {
        let folder = scratch("pick");
        write_session(&folder, "1000_old", "1000_old", "F:\\p");
        write_session(&folder, "3000_other", "3000_other", "F:\\elsewhere");
        write_session(&folder, "4000_b", "4000_b", "F:\\p\\");
        write_session(&folder, "2500_a", "2500_a", "f:/P");
        let found = find_new_session(&folder, "F:/p", 2000, &[], &[]).unwrap();
        assert_eq!(found, FoundSession { id: "2500_a".into(), model: Some("cline-free/x".into()) });
        let next = find_new_session(&folder, "F:/p", 2000, &[], &["2500_a".into()]).unwrap();
        assert_eq!(next.id, "4000_b");
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_later_tab_skips_the_session_an_earlier_tab_waits_for() {
        let folder = scratch("order");
        write_session(&folder, "2500_a", "2500_a", "F:/p");
        write_session(&folder, "4000_b", "4000_b", "F:/p");
        let later_tab = find_new_session(&folder, "F:/p", 2000, &[1000], &[]).unwrap();
        assert_eq!(later_tab.id, "4000_b");
        let only_one_session = find_new_session(&folder.join("none"), "F:/p", 2000, &[1000], &[]);
        assert_eq!(only_one_session, None);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn nothing_new_or_no_folder_is_none() {
        let folder = scratch("none");
        write_session(&folder, "1000_old", "1000_old", "F:/p");
        assert_eq!(find_new_session(&folder, "F:/p", 2000, &[], &[]), None);
        assert_eq!(find_new_session(&folder.join("missing"), "F:/p", 0, &[], &[]), None);
        let _ = std::fs::remove_dir_all(&folder);
    }
}
