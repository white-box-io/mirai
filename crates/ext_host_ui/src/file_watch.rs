//! `MainThreadFileSystemEventService.$watch` / `$unwatch`: an extension's file watcher. The OS watcher collects
//! changes; every 150 ms the batch goes to the host as `ExtHostFileSystemEventService.$onFileEvent`, with the
//! watch's session when the extension asked for correlated events.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui_kit::*;
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher as _};
use serde_json::{Value, json};
use vscode_exthost::main_thread::UiRequest;

use crate::ExtHost;
use crate::commands::file_path;

const FLUSH_EVERY: Duration = Duration::from_millis(150);
/// Folders whose changes no extension needs and that churn during builds.
const SKIPPED_FOLDERS: [&str; 4] = [".git", "node_modules", "target", "vendor"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Change {
    Created,
    Changed,
    Deleted,
}

/// Changes waiting to be sent, per watch session (None: not correlated).
#[derive(Default, Debug)]
pub(crate) struct Pending {
    changes: HashMap<Option<u64>, BTreeSet<(PathBuf, Change)>>,
}

impl Pending {
    fn add(&mut self, session: Option<u64>, path: PathBuf, change: Change) {
        let set = self.changes.entry(session).or_default();
        // A file created then changed in one batch is just created; deleted wins over the rest.
        if change == Change::Changed && set.contains(&(path.clone(), Change::Created)) {
            return;
        }
        if change == Change::Deleted {
            set.remove(&(path.clone(), Change::Created));
            set.remove(&(path.clone(), Change::Changed));
        }
        set.insert((path, change));
    }

    /// The `$onFileEvent` arguments to send, one per session, and nothing left behind.
    pub(crate) fn take_events(&mut self) -> Vec<Value> {
        let mut events = Vec::new();
        for (session, set) in self.changes.drain() {
            let list = |wanted: Change| set.iter().filter(|(_, change)| *change == wanted).map(|(path, _)| file_uri(path)).collect::<Vec<_>>();
            let mut event = json!({ "created": list(Change::Created), "changed": list(Change::Changed), "deleted": list(Change::Deleted) });
            if let Some(session) = session {
                event["session"] = json!(session);
            }
            events.push(event);
        }
        events
    }
}

/// `C:\p\a.js` as UriComponents (`/c:/p/a.js`).
fn file_uri(path: &Path) -> Value {
    let text = path.to_string_lossy().replace('\\', "/");
    let mut rooted = if text.starts_with('/') { text } else { format!("/{text}") };
    if rooted.len() > 2 && rooted.as_bytes()[1].is_ascii_alphabetic() && rooted.as_bytes()[2] == b':' {
        rooted[1..2].make_ascii_lowercase();
    }
    json!({ "$mid": 1, "scheme": "file", "authority": "", "path": rooted, "query": "", "fragment": "" })
}

fn skipped(path: &Path) -> bool {
    path.components().any(|part| part.as_os_str().to_str().is_some_and(|name| SKIPPED_FOLDERS.contains(&name)))
}

fn change_of(kind: &EventKind) -> Option<Change> {
    match kind {
        EventKind::Create(_) => Some(Change::Created),
        EventKind::Modify(_) => Some(Change::Changed),
        EventKind::Remove(_) => Some(Change::Deleted),
        _ => None,
    }
}

/// The OS watchers by session, the changes waiting, and whether the flush loop runs.
#[derive(Default)]
pub(crate) struct FileWatches {
    watchers: HashMap<u64, RecommendedWatcher>,
    pending: Arc<Mutex<Pending>>,
    flushing: bool,
}

impl ExtHost {
    pub(crate) fn handle_file_watch_request(&mut self, request: UiRequest, cx: &mut Context<Self>) {
        match request.method.as_str() {
            "$watch" => self.start_watch(&request, cx),
            "$unwatch" => {
                let session = request.json(0).as_u64().unwrap_or_default();
                self.file_watches.watchers.remove(&session);
            }
            _ => {}
        }
        self.reply(request.req, Value::Null);
    }

    fn start_watch(&mut self, request: &UiRequest, cx: &mut Context<Self>) {
        let session = request.json(1).as_u64().unwrap_or_default();
        let Some(root) = file_path(&request.json(2)) else { return };
        let recursive = request.json(3)["recursive"] == true;
        let correlated = request.json(4) == true;
        let pending = self.file_watches.pending.clone();
        let tag = correlated.then_some(session);
        let watcher = notify::recommended_watcher(move |result: notify::Result<notify::Event>| {
            let Ok(event) = result else { return };
            let Some(change) = change_of(&event.kind) else { return };
            let mut pending = pending.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            for path in event.paths.into_iter().filter(|path| !skipped(path)) {
                pending.add(tag, path, change);
            }
        });
        let Ok(mut watcher) = watcher else { return };
        let mode = if recursive { RecursiveMode::Recursive } else { RecursiveMode::NonRecursive };
        if watcher.watch(&root, mode).is_err() {
            return;
        }
        self.file_watches.watchers.insert(session, watcher);
        self.start_flushing(cx);
    }

    fn start_flushing(&mut self, cx: &mut Context<Self>) {
        if self.file_watches.flushing {
            return;
        }
        self.file_watches.flushing = true;
        let pending = self.file_watches.pending.clone();
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(FLUSH_EVERY).await;
                let events = pending.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).take_events();
                let alive = this.update(cx, |host, _| {
                    for event in events {
                        host.send("ExtHostFileSystemEventService", "$onFileEvent", vec![event]);
                    }
                    !host.file_watches.watchers.is_empty()
                });
                if !matches!(alive, Ok(true)) {
                    let _ = this.update(cx, |host, _| host.file_watches.flushing = false);
                    break;
                }
            }
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn batches_merge_per_session_and_deleted_wins() {
        let mut pending = Pending::default();
        pending.add(Some(7), PathBuf::from("C:\\p\\a.js"), Change::Created);
        pending.add(Some(7), PathBuf::from("C:\\p\\a.js"), Change::Changed);
        pending.add(Some(7), PathBuf::from("C:\\p\\b.js"), Change::Changed);
        pending.add(Some(7), PathBuf::from("C:\\p\\b.js"), Change::Deleted);
        let events = pending.take_events();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0]["session"], 7);
        assert_eq!(events[0]["created"][0]["path"], "/c:/p/a.js");
        assert_eq!(events[0]["changed"].as_array().unwrap().len(), 0);
        assert_eq!(events[0]["deleted"][0]["path"], "/c:/p/b.js");
        assert!(pending.take_events().is_empty());
    }

    #[::core::prelude::v1::test]
    fn build_and_vcs_folders_are_skipped() {
        assert!(skipped(Path::new("C:\\p\\node_modules\\x\\a.js")));
        assert!(skipped(Path::new("C:\\p\\.git\\index")));
        assert!(!skipped(Path::new("C:\\p\\src\\a.js")));
    }
}
