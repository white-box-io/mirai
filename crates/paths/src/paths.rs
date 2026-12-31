//! Where Mirai keeps its files. Everything lives in `~/.mirai`; Mirai never reads `~/.t3` or `~/.pointx4`
//! after the first-run import.

use std::path::PathBuf;
use std::sync::OnceLock;

pub mod ide;
pub mod mirai_servers;
pub mod old_folder;
pub mod open_request;
pub mod open_uri;
pub mod safe_file;
pub mod scope;

pub const DEFAULT_MCP_PORT: u16 = 10130;
/// Where XAMPP puts mysql.exe by default.
pub const DEFAULT_LOCAL_MYSQL: &str = r"F:\Apache\xampp\mysql\bin\mysql.exe";

/// One value from `preferences.json`, read straight from disk (this crate sits below the one that owns the file).
fn preference(key: &str) -> Option<serde_json::Value> {
    let text = std::fs::read_to_string(preferences_file()).ok()?;
    serde_json::from_str::<serde_json::Value>(&text).ok()?.get(key).cloned()
}

/// Port of Mirai's own MCP server and MCP router (localhost only). Read once: a change needs a restart.
pub fn mcp_port() -> u16 {
    static PORT: OnceLock<u16> = OnceLock::new();
    *PORT.get_or_init(|| {
        preference("mcp_port").and_then(|port| port.as_u64()).and_then(|port| u16::try_from(port).ok()).filter(|port| *port >= 1024).unwrap_or(DEFAULT_MCP_PORT)
    })
}

/// The dev MCP (UI tests) sits one port above mirai-mcp.
pub fn dev_mcp_port() -> u16 {
    mcp_port() + 1
}

/// mysql.exe used to load pulled tables into the local database.
pub fn local_mysql() -> PathBuf {
    let saved = preference("local_mysql").and_then(|path| path.as_str().map(str::trim).map(String::from)).filter(|path| !path.is_empty());
    PathBuf::from(saved.unwrap_or_else(|| DEFAULT_LOCAL_MYSQL.to_string()))
}

/// MySQL connections list.
pub fn mysql_connections_file() -> PathBuf {
    mirai_dir().join("mysql.json")
}

pub fn home_dir() -> PathBuf {
    PathBuf::from(std::env::var("USERPROFILE").unwrap_or_else(|_| ".".into()))
}

/// `~/.mirai`. `MIRAI_HOME` points at another folder (tests). While the old `~/.hive` could not be
/// moved yet (a file in it was open), Mirai keeps using it.
pub fn mirai_dir() -> PathBuf {
    if let Ok(folder) = std::env::var("MIRAI_HOME") {
        return PathBuf::from(folder);
    }
    let new_folder = home_dir().join(".mirai");
    let old_folder = home_dir().join(".hive");
    if !new_folder.exists() && old_folder.is_dir() { old_folder } else { new_folder }
}

/// Agent accounts, same shape as T3's `settings.json` (`providerInstances`, `providerLimits`).
pub fn agents_file() -> PathBuf {
    mirai_dir().join("agents.json")
}

/// MCP servers every agent gets, same shape as Claude Code's `.mcp.json`.
pub fn mcp_file() -> PathBuf {
    mirai_dir().join("mcp.json")
}

/// Rules for every worker, every session.
pub fn rules_file() -> PathBuf {
    mirai_dir().join("rules.md")
}

/// Lessons for every project, one line each; the latest go to every session.
pub fn global_lessons_file() -> PathBuf {
    mirai_dir().join("lessons.md")
}

pub fn brain_dir() -> PathBuf {
    mirai_dir().join("brain")
}

pub fn templates_dir() -> PathBuf {
    mirai_dir().join("templates")
}

/// Saved projects: title, folder, worker rules.
pub fn projects_file() -> PathBuf {
    mirai_dir().join("projects.json")
}

/// Thread history.
pub fn threads_file() -> PathBuf {
    mirai_dir().join("threads.json")
}

/// `~/.mirai/inbox/<session id>.json`: messages waiting for a running agent's next tool step.
pub fn inbox_file(session_id: &str) -> PathBuf {
    let safe_id: String = session_id.chars().map(|letter| if letter.is_ascii_alphanumeric() || letter == '-' || letter == '_' { letter } else { '_' }).collect();
    mirai_dir().join("inbox").join(format!("{safe_id}.json"))
}

pub fn crash_log_file() -> PathBuf {
    mirai_dir().join("crash.log")
}

pub fn recovery_dir() -> PathBuf {
    mirai_dir().join("recovery")
}

/// Small choices that survive a restart: workspaces, theme, folded projects.
pub fn preferences_file() -> PathBuf {
    mirai_dir().join("preferences.json")
}

/// Where the first-run import copies from.
pub mod import_sources {
    use super::home_dir;
    use std::path::PathBuf;

    pub fn t3_settings_file() -> PathBuf {
        home_dir().join(".t3").join("userdata").join("settings.json")
    }

    pub fn t3_database_file() -> PathBuf {
        home_dir().join(".t3").join("userdata").join("statev2.sqlite")
    }

    pub fn t3_brain_dir() -> PathBuf {
        home_dir().join(".t3").join("brain")
    }

    pub fn pointx4_dir() -> PathBuf {
        home_dir().join(".pointx4")
    }
}
