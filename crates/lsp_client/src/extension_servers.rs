//! Language servers that come from installed extensions. Finding the command can download a server,
//! so it runs on a background thread; the file that asked gets the server once it is ready.

use crate::client::LspClient;
use crate::manager::{Attached, LspManager, root_for};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub struct ExtensionServerChoice {
    pub extension_id: String,
    pub language_name: String,
    pub server_id: String,
}

#[derive(Clone)]
pub struct ExtensionCommand {
    pub program: PathBuf,
    pub args: Vec<String>,
}

pub trait ExtensionServerSource: Send + Sync {
    /// Cheap: the server an installed extension offers for this file, if any.
    fn choose(&self, path: &Path) -> Option<ExtensionServerChoice>;
    /// Slow: asks the extension for the start command. May download the server.
    fn command(&self, choice: &ExtensionServerChoice, project_root: &Path) -> Result<ExtensionCommand, String>;
}

enum Preparation {
    Running,
    Ready(ExtensionCommand),
    Failed(String),
}

enum Step {
    Started,
    Waiting,
    Ready(ExtensionCommand),
    Failed(String),
}

type PreparationKey = (String, PathBuf);

#[derive(Default)]
pub(crate) struct Preparations {
    by_server: Arc<Mutex<HashMap<PreparationKey, Preparation>>>,
}

impl Preparations {
    fn step(&self, source: &Arc<dyn ExtensionServerSource>, choice: ExtensionServerChoice, root: &Path) -> Step {
        let Ok(mut by_server) = self.by_server.lock() else { return Step::Failed("extension servers are unavailable".to_string()) };
        let key = (choice.server_id.clone(), root.to_path_buf());
        match by_server.get(&key) {
            Some(Preparation::Running) => Step::Waiting,
            Some(Preparation::Ready(command)) => Step::Ready(command.clone()),
            Some(Preparation::Failed(note)) => {
                let note = note.clone();
                by_server.remove(&key);
                Step::Failed(note)
            }
            None => {
                by_server.insert(key.clone(), Preparation::Running);
                self.prepare_in_background(source.clone(), choice, key);
                Step::Started
            }
        }
    }

    fn any_running(&self) -> bool {
        self.by_server.lock().map(|by_server| by_server.values().any(|state| matches!(state, Preparation::Running))).unwrap_or(false)
    }

    fn prepare_in_background(&self, source: Arc<dyn ExtensionServerSource>, choice: ExtensionServerChoice, key: PreparationKey) {
        let by_server = self.by_server.clone();
        std::thread::spawn(move || {
            let outcome = match source.command(&choice, &key.1) {
                Ok(command) => Preparation::Ready(command),
                Err(note) => Preparation::Failed(note),
            };
            if let Ok(mut by_server) = by_server.lock() {
                by_server.insert(key, outcome);
            }
        });
    }
}

static INTERNED: Mutex<Option<HashSet<&'static str>>> = Mutex::new(None);

/// Server and language names live for the whole run; there are only a handful.
fn intern(text: &str) -> &'static str {
    let Ok(mut guard) = INTERNED.lock() else { return "extension" };
    let names = guard.get_or_insert_with(HashSet::new);
    if let Some(existing) = names.get(text) {
        return *existing;
    }
    let leaked: &'static str = Box::leak(text.to_string().into_boxed_str());
    names.insert(leaked);
    leaked
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    struct FailingSource;

    impl ExtensionServerSource for FailingSource {
        fn choose(&self, path: &Path) -> Option<ExtensionServerChoice> {
            let known = path.extension().is_some_and(|extension| extension == "zzz");
            known.then(|| ExtensionServerChoice { extension_id: "demo".into(), language_name: "Zzz".into(), server_id: "zzz-ls".into() })
        }

        fn command(&self, _choice: &ExtensionServerChoice, _project_root: &Path) -> Result<ExtensionCommand, String> {
            Err("download failed".to_string())
        }
    }

    #[::core::prelude::v1::test]
    fn files_no_extension_serves_are_skipped() {
        let mut manager = LspManager::new();
        manager.set_extension_source(Arc::new(FailingSource));
        assert!(manager.attach(Path::new("C:/p/a.other"), Path::new("C:/p")).unwrap().is_none());
    }

    #[::core::prelude::v1::test]
    fn a_failed_preparation_is_reported_once_the_thread_finishes() {
        let mut manager = LspManager::new();
        manager.set_extension_source(Arc::new(FailingSource));
        let first = manager.attach(Path::new("C:/p/a.zzz"), Path::new("C:/p"));
        assert!(first.err().is_some_and(|note| note.contains("Preparing")));
        for _ in 0..100 {
            match manager.attach(Path::new("C:/p/a.zzz"), Path::new("C:/p")) {
                Err(note) => return assert_eq!(note, "download failed"),
                Ok(_) => std::thread::sleep(Duration::from_millis(20)),
            }
        }
        panic!("preparation never finished");
    }
}

impl LspManager {
    pub fn set_extension_source(&mut self, source: Arc<dyn ExtensionServerSource>) {
        self.extension_source = Some(source);
    }

    /// True while an extension server command is still being prepared on a background thread.
    pub fn is_preparing_extension_server(&self) -> bool {
        self.preparations.any_running()
    }

    /// `Ok(None)`: no extension server for this file, or it is still being prepared.
    pub(crate) fn attach_extension_server(&mut self, path: &Path, project_root: &Path) -> Result<Option<Attached>, String> {
        let Some(source) = self.extension_source.clone() else { return Ok(None) };
        let Some(choice) = source.choose(path) else { return Ok(None) };
        let name = intern(&choice.server_id);
        let language_id = intern(&choice.language_name.to_lowercase());
        if self.disabled.iter().any(|disabled| disabled == name) || self.unavailable.contains(name) {
            return Ok(None);
        }
        let root = root_for(path, project_root);
        let key = (name, root.clone());
        if let Some(client) = self.clients.get(&key) {
            if client.is_alive() {
                return Ok(Some(Attached { client: client.clone(), language_id }));
            }
            self.clients.remove(&key);
        }
        let notice = format!("Preparing the {name} language server…");
        match self.preparations.step(&source, choice, &root) {
            Step::Started => Err(notice),
            Step::Waiting => Ok(None),
            Step::Failed(note) => {
                self.unavailable.insert(name);
                Err(note)
            }
            Step::Ready(command) => self.start_extension_client(key, command, language_id),
        }
    }

    fn start_extension_client(&mut self, key: (&'static str, PathBuf), command: ExtensionCommand, language_id: &'static str) -> Result<Option<Attached>, String> {
        let args: Vec<&str> = command.args.iter().map(String::as_str).collect();
        match LspClient::start(key.0, &command.program, &args, &key.1) {
            Ok(client) => {
                self.clients.insert(key, client.clone());
                Ok(Some(Attached { client, language_id }))
            }
            Err(note) => {
                self.unavailable.insert(key.0);
                Err(note)
            }
        }
    }
}
