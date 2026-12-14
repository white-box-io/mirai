//! Terminal sessions kept as threads, so closing a tab never loses the conversation.
//! Stored as one JSON list in `~/.mirai/terminal_threads.json`.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct TerminalThread {
    pub id: String,
    pub cli: String,
    pub folder: String,
    pub project: String,
    pub title: String,
    #[serde(default)]
    pub archived: bool,
    #[serde(default)]
    pub created_ms: u64,
    #[serde(default)]
    pub claude_session: Option<String>,
    #[serde(default)]
    pub codex_session: Option<String>,
    #[serde(default)]
    pub cline_session: Option<String>,
}

impl TerminalThread {
    pub fn new(cli: &str, folder: &str, project: &str, title: &str) -> TerminalThread {
        let created_ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|elapsed| elapsed.as_millis() as u64).unwrap_or(0);
        TerminalThread {
            id: uuid::Uuid::new_v4().to_string(),
            cli: cli.to_string(),
            folder: folder.to_string(),
            project: project.to_string(),
            title: title.to_string(),
            archived: false,
            created_ms,
            claude_session: None,
            codex_session: None,
            cline_session: None,
        }
    }
}

fn threads_file() -> PathBuf {
    paths::mirai_dir().join("terminal_threads.json")
}

pub fn load() -> Vec<TerminalThread> {
    paths::safe_file::read_or_quarantine(&threads_file(), |text| serde_json::from_str(text).ok()).unwrap_or_default()
}

pub fn save(threads: &[TerminalThread]) {
    let Ok(text) = serde_json::to_string_pretty(threads) else { return };
    if let Err(error) = paths::safe_file::atomic_write(&threads_file(), text.as_bytes()) {
        eprintln!("could not save terminal threads: {error}");
    }
}

pub fn get(id: &str) -> Option<TerminalThread> {
    load().into_iter().find(|thread| thread.id == id)
}

pub fn upsert(thread: TerminalThread) {
    let mut threads = load();
    match threads.iter_mut().find(|existing| existing.id == thread.id) {
        Some(existing) => *existing = thread,
        None => threads.push(thread),
    }
    save(&threads);
}

fn change(id: &str, apply: impl FnOnce(&mut TerminalThread)) {
    let mut threads = load();
    if let Some(thread) = threads.iter_mut().find(|thread| thread.id == id) {
        apply(thread);
        save(&threads);
    }
}

pub fn rename(id: &str, title: &str) {
    change(id, |thread| thread.title = title.to_string());
}

pub fn remove(ids: &[String]) {
    let mut threads = load();
    threads.retain(|thread| !ids.contains(&thread.id));
    save(&threads);
}

pub fn set_archived(id: &str, archived: bool) {
    change(id, |thread| thread.archived = archived);
}

/// Only a `Some` replaces the stored id.
pub fn set_sessions(id: &str, claude: Option<String>, codex: Option<String>, cline: Option<String>) {
    change(id, |thread| apply_sessions(thread, claude, codex, cline));
}

fn apply_sessions(thread: &mut TerminalThread, claude: Option<String>, codex: Option<String>, cline: Option<String>) {
    if claude.is_some() {
        thread.claude_session = claude;
    }
    if codex.is_some() {
        thread.codex_session = codex;
    }
    if cline.is_some() {
        thread.cline_session = cline;
    }
}

static SAVE_LOCK: Mutex<()> = Mutex::new(());
static LATEST_SAVE_TICKET: AtomicU64 = AtomicU64::new(0);

/// The stored list kept in memory: read once, changed in memory, written by `save_later`.
pub struct ThreadStore {
    threads: Vec<TerminalThread>,
    modified: Option<SystemTime>,
    saves_in_flight: Arc<AtomicUsize>,
}

fn file_modified() -> Option<SystemTime> {
    std::fs::metadata(threads_file()).and_then(|metadata| metadata.modified()).ok()
}

impl ThreadStore {
    pub fn load() -> Self {
        Self { threads: load(), modified: file_modified(), saves_in_flight: Arc::new(AtomicUsize::new(0)) }
    }

    /// Reads the file again when another part of Mirai changed it (a stat, not a read, when nothing changed).
    fn pick_up_outside_changes(&mut self) {
        if self.saves_in_flight.load(Ordering::SeqCst) > 0 {
            return;
        }
        let modified = file_modified();
        if modified != self.modified {
            self.threads = load();
            self.modified = modified;
        }
    }

    pub fn get(&mut self, id: &str) -> Option<TerminalThread> {
        self.pick_up_outside_changes();
        self.threads.iter().find(|thread| thread.id == id).cloned()
    }

    pub fn upsert(&mut self, thread: TerminalThread) {
        self.pick_up_outside_changes();
        match self.threads.iter_mut().find(|existing| existing.id == thread.id) {
            Some(existing) => *existing = thread,
            None => self.threads.push(thread),
        }
    }

    /// Only a `Some` replaces the stored id. True when something changed.
    pub fn set_sessions(&mut self, id: &str, claude: Option<String>, codex: Option<String>, cline: Option<String>) -> bool {
        self.pick_up_outside_changes();
        let Some(thread) = self.threads.iter_mut().find(|thread| thread.id == id) else { return false };
        let before = thread.clone();
        apply_sessions(thread, claude, codex, cline);
        *thread != before
    }

    /// Writes the list on a background thread; of several queued writes only the newest one lands.
    pub fn save_later(&self, cx: &gpui_kit::App) {
        let threads = self.threads.clone();
        let ticket = LATEST_SAVE_TICKET.fetch_add(1, Ordering::SeqCst) + 1;
        let in_flight = self.saves_in_flight.clone();
        in_flight.fetch_add(1, Ordering::SeqCst);
        cx.background_executor().spawn(async move {
            {
                let _guard = SAVE_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                if LATEST_SAVE_TICKET.load(Ordering::SeqCst) == ticket {
                    save(&threads);
                }
            }
            in_flight.fetch_sub(1, Ordering::SeqCst);
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upsert_rename_archive_and_sessions() {
        let folder = std::env::temp_dir().join(format!("mirai-terminal-threads-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&folder).unwrap();
        unsafe { std::env::set_var("MIRAI_HOME", &folder) };

        assert!(load().is_empty());
        let thread = TerminalThread::new("Codex", "F:/app", "app", "Codex · app");
        let id = thread.id.clone();
        upsert(thread.clone());
        upsert(thread);
        assert_eq!(load().len(), 1);

        rename(&id, "Fix login");
        assert_eq!(get(&id).unwrap().title, "Fix login");

        set_archived(&id, true);
        assert!(get(&id).unwrap().archived);
        set_archived(&id, false);
        assert!(!get(&id).unwrap().archived);

        set_sessions(&id, Some("claude-1".into()), None, None);
        set_sessions(&id, None, Some("codex-1".into()), None);
        let stored = get(&id).unwrap();
        assert_eq!(stored.claude_session.as_deref(), Some("claude-1"));
        assert_eq!(stored.codex_session.as_deref(), Some("codex-1"));
        assert_eq!(stored.cline_session, None);

        assert!(get("missing").is_none());
        let _ = std::fs::remove_dir_all(&folder);
    }
}
