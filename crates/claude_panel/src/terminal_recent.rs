//! The last terminals opened from the launcher, kept in `~/.mirai/terminal_recent.json` for "Quick start".

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

const MAX_RECENT: usize = 4;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub(crate) struct RecentLaunch {
    #[serde(default)]
    pub project: Option<(String, String)>,
    pub run: String,
    #[serde(default)]
    pub account_id: Option<String>,
    #[serde(default)]
    pub account_label: Option<String>,
}

impl RecentLaunch {
    fn same_combo(&self, other: &RecentLaunch) -> bool {
        let folder = |launch: &RecentLaunch| launch.project.as_ref().map(|(folder, _)| folder.clone());
        folder(self) == folder(other) && self.run == other.run && self.account_id == other.account_id
    }
}

fn recent_file() -> PathBuf {
    paths::mirai_dir().join("terminal_recent.json")
}

pub(crate) fn load() -> Vec<RecentLaunch> {
    let mut list: Vec<RecentLaunch> = std::fs::read_to_string(recent_file()).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
    list.truncate(MAX_RECENT);
    list
}

pub(crate) fn remember(launch: RecentLaunch) {
    let mut list = load();
    list.retain(|existing| !existing.same_combo(&launch));
    list.insert(0, launch);
    list.truncate(MAX_RECENT);
    let Ok(text) = serde_json::to_string_pretty(&list) else { return };
    let path = recent_file();
    let temporary = path.with_extension(format!("json.{}.tmp", std::process::id()));
    if std::fs::write(&temporary, text).is_ok() {
        let _ = std::fs::rename(&temporary, &path);
    }
}
