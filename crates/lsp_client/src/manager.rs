//! One server per (language, project root), started the first time a matching file opens.

use crate::client::LspClient;
use crate::servers::{language_for_extension, language_id_for_extension, pick_server};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub struct Attached {
    pub client: Arc<LspClient>,
    pub language_id: &'static str,
}

#[derive(Default)]
pub struct LspManager {
    pub(crate) clients: HashMap<(&'static str, PathBuf), Arc<LspClient>>,
    pub(crate) unavailable: HashSet<&'static str>,
    pub(crate) disabled: Vec<String>,
}

impl LspManager {
    pub fn new() -> Self {
        Self::default()
    }

    /// Language group names (rust, php, typescript, python, css, html, json) that get no server.
    /// Running servers of a disabled group stop now; a group turned back on starts at the next file open.
    pub fn set_disabled(&mut self, languages: Vec<String>) {
        self.disabled = languages;
        self.unavailable.clear();
        let disabled = &self.disabled;
        self.clients.retain(|(language, _), client| {
            let keep = !disabled.iter().any(|name| name == language);
            if !keep {
                client.stop();
            }
            keep
        });
    }

    /// Stops servers that have had no open file for ten minutes and forgets servers that died.
    pub fn stop_idle(&mut self) {
        let now = Instant::now();
        self.clients.retain(|_, client| {
            if !client.is_alive() {
                return false;
            }
            let idle = should_stop(client.open_document_count(), client.last_activity(), now, IDLE_LIMIT);
            if idle {
                client.stop();
            }
            !idle
        });
    }

    /// Stops, right away, servers of other project roots that have no open file.
    /// Call it when the window switches project, so the old project's servers don't wait out the idle limit.
    pub fn stop_unused_outside(&mut self, project_root: &Path) {
        self.clients.retain(|(_, root), client| {
            if !client.is_alive() {
                return false;
            }
            let unused = root.as_path() != project_root && client.open_document_count() == 0;
            if unused {
                client.stop();
            }
            !unused
        });
    }

    /// Stops every server and returns when they are gone. Call it when the app quits.
    pub fn stop_all(&mut self) {
        let workers: Vec<_> = self
            .clients
            .drain()
            .map(|(_, client)| std::thread::spawn(move || client.stop_and_wait(STOP_ALL_TIMEOUT)))
            .collect();
        for worker in workers {
            let _ = worker.join();
        }
    }

    pub fn running(&self) -> Vec<ServerInfo> {
        let now = Instant::now();
        let mut servers: Vec<ServerInfo> = self.clients.values().filter(|client| client.is_alive()).map(|client| server_info(client, now)).collect();
        servers.sort_by(|first, second| first.name.cmp(&second.name).then_with(|| first.root.cmp(&second.root)));
        servers
    }

    pub fn running_clients(&self, root: &Path) -> Vec<Arc<LspClient>> {
        self.clients.iter().filter(|((_, server_root), client)| server_root == root && client.is_alive()).map(|(_, client)| client.clone()).collect()
    }

    /// `Ok(None)`: no server for this file. `Err(note)`: a server is missing or failed; said once per language.
    pub fn attach(&mut self, path: &Path, project_root: &Path) -> Result<Option<Attached>, String> {
        let Some(extension) = path.extension().map(|extension| extension.to_string_lossy().into_owned()) else { return Ok(None) };
        let Some(language) = language_for_extension(&extension) else { return Ok(None) };
        if self.disabled.iter().any(|name| name == language.name) || self.unavailable.contains(language.name) {
            return Ok(None);
        }
        let root = root_for(path, project_root);
        let key = (language.name, root.clone());
        let language_id = language_id_for_extension(&extension);
        if let Some(client) = self.clients.get(&key) {
            if client.is_alive() {
                return Ok(Some(Attached { client: client.clone(), language_id }));
            }
            self.clients.remove(&key);
        }
        let Some((candidate, program)) = pick_server(language) else {
            self.unavailable.insert(language.name);
            let wanted: Vec<_> = language.candidates.iter().map(|candidate| candidate.command).collect();
            return Err(format!("No language server for {} files ({} not found on PATH)", language.name, wanted.join(" or ")));
        };
        match LspClient::start(candidate.name, &program, candidate.args, &root) {
            Ok(client) => {
                self.clients.insert(key, client.clone());
                Ok(Some(Attached { client, language_id }))
            }
            Err(error) => {
                self.unavailable.insert(language.name);
                Err(error)
            }
        }
    }
}

/// A server with no open file and no activity for this long is shut down.
pub const IDLE_LIMIT: Duration = Duration::from_secs(10 * 60);

const STOP_ALL_TIMEOUT: Duration = Duration::from_millis(1000);

pub fn should_stop(open_documents: usize, last_activity: Instant, now: Instant, limit: Duration) -> bool {
    open_documents == 0 && now.saturating_duration_since(last_activity) >= limit
}

/// What Settings → Language servers shows for one running server.
pub struct ServerInfo {
    pub name: String,
    pub root: PathBuf,
    pub process_id: u32,
    pub open_documents: usize,
    pub idle: Duration,
}

fn server_info(client: &LspClient, now: Instant) -> ServerInfo {
    ServerInfo {
        name: client.name().to_string(),
        root: client.root().to_path_buf(),
        process_id: client.process_id(),
        open_documents: client.open_document_count(),
        idle: now.saturating_duration_since(client.last_activity()),
    }
}

pub(crate) fn root_for(path: &Path, project_root: &Path) -> PathBuf {
    if path.starts_with(project_root) {
        return project_root.to_path_buf();
    }
    path.parent().map(Path::to_path_buf).unwrap_or_else(|| project_root.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stopping_an_empty_manager_returns_at_once() {
        let mut manager = LspManager::new();
        manager.stop_all();
        assert!(manager.running().is_empty());
    }

    #[test]
    fn files_without_a_server_are_skipped_quietly() {
        let mut manager = LspManager::new();
        let attached = manager.attach(Path::new("C:/p/readme.md"), Path::new("C:/p")).unwrap();
        assert!(attached.is_none());
    }

    #[test]
    fn disabled_languages_are_skipped() {
        let mut manager = LspManager::new();
        manager.set_disabled(vec!["rust".to_string()]);
        assert!(manager.attach(Path::new("C:/p/main.rs"), Path::new("C:/p")).unwrap().is_none());
    }

    fn minutes(count: u64) -> Duration {
        Duration::from_secs(count * 60)
    }

    #[test]
    fn a_server_with_open_files_never_stops() {
        let start = Instant::now();
        assert!(!should_stop(1, start, start + minutes(60), IDLE_LIMIT));
    }

    #[test]
    fn an_empty_server_stops_after_the_limit() {
        let start = Instant::now();
        assert!(!should_stop(0, start, start + minutes(9), IDLE_LIMIT));
        assert!(should_stop(0, start, start + minutes(10), IDLE_LIMIT));
        assert!(should_stop(0, start, start + minutes(11), IDLE_LIMIT));
    }

    #[test]
    fn a_clock_that_runs_backwards_does_not_stop_a_server() {
        let start = Instant::now();
        assert!(!should_stop(0, start + minutes(20), start, IDLE_LIMIT));
    }

    #[test]
    fn a_file_outside_the_project_uses_its_own_folder() {
        assert_eq!(root_for(Path::new("C:/other/a.rs"), Path::new("C:/p")), Path::new("C:/other"));
        assert_eq!(root_for(Path::new("C:/p/src/a.rs"), Path::new("C:/p")), Path::new("C:/p"));
    }
}
