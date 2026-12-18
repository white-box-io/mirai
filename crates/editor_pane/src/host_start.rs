//! Starts the extension host the first time a file opens that Prettier can format, and sends every eligible open
//! file to it. Needs three things on disk, else the host stays off and the old formatters run:
//! the host bundle (`MIRAI_EXTHOST_APP`, default `~/.mirai/exthost/app`, with `out-exthost/bootstrap-exthost.js`),
//! Node 22.10 or newer (`MIRAI_EXTHOST_NODE`, Mirai's own copy, next to mirai.exe, or PATH), and at least one
//! installed VS Code extension with code (`~/.mirai/vscode-extensions`).

use super::*;

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::Map;
use vscode_exthost::docs::sync::{DocumentSync, OpenText};
use vscode_exthost::features::formatting::Formatting;
use vscode_exthost::node::{self, Search};
use vscode_exthost::scan::{ScannedExtension, scan_extension};
use vscode_exthost::supervisor::{Config, StartedHook, Supervisor};
use vscode_exthost::{Runtime, VSCODE_API_VERSION};

use crate::host_edits::{doc_uri, host_language_id, is_host_language};
use crate::host_link::{HostDoc, LinkState, RunningHost, Snapshots, open_snapshot, trace_enabled};

/// A real text file the user can edit, small enough to sync.
pub(crate) fn is_host_eligible(file: &OpenFile) -> bool {
    !file.read_only && !file.loading && !file.large_readonly && !file.very_large && !file.image_view && !file.is_pdf && !file.is_audio && !file.markdown_view
}

fn wants_host(file: &OpenFile) -> bool {
    is_host_eligible(file) && is_host_language(&host_language_id(&file.path))
}

fn bundle_folder() -> PathBuf {
    std::env::var_os("MIRAI_EXTHOST_APP").map(PathBuf::from).unwrap_or_else(|| paths::mirai_dir().join("exthost").join("app"))
}

fn scan_installed_extensions() -> Vec<ScannedExtension> {
    vscode_ext::installed().iter().filter_map(|installed| scan_extension(&installed.folder, false).ok()).filter(ScannedExtension::has_code).collect()
}

/// Blocking disk and process work; call it off the UI thread.
fn prepare_config(folders: Vec<PathBuf>) -> Result<Config, String> {
    let app_root = bundle_folder();
    let entry = app_root.join("out-exthost").join("bootstrap-exthost.js");
    if !entry.is_file() {
        return Err(format!("no extension host bundle at {}", entry.display()));
    }
    let search = Search { explicit: std::env::var_os("MIRAI_EXTHOST_NODE").map(PathBuf::from), data_dir: Some(paths::mirai_dir()) };
    let found = node::find(Runtime::Node, &search)?;
    let extensions = scan_installed_extensions();
    if extensions.is_empty() {
        return Err("no installed VS Code extension has code".to_string());
    }
    let user_data = paths::mirai_dir().join("exthost").join("user-data");
    std::fs::create_dir_all(&user_data).map_err(|error| format!("could not create {}: {error}", user_data.display()))?;
    Ok(Config {
        runtime: Runtime::Node,
        executable: found.executable,
        app_root,
        user_data,
        folders,
        extensions,
        settings: Map::new(),
        version: VSCODE_API_VERSION.to_string(),
        startup_events: vec!["*".to_string(), "onStartupFinished".to_string()],
    })
}

/// After a host restart the editor's documents go in again. The first start has nothing to resend.
fn restart_hook(docs: Arc<OnceLock<DocumentSync>>) -> StartedHook {
    let first_start = AtomicBool::new(true);
    Arc::new(move || {
        if first_start.swap(false, Ordering::SeqCst) {
            return;
        }
        if let Some(docs) = docs.get() {
            docs.resend_all();
        }
    })
}

fn snapshot_text_provider(snapshots: Snapshots) -> vscode_exthost::docs::sync::TextProvider {
    Arc::new(move |key| {
        let all = snapshots.read().ok()?;
        all.get(key).map(|snapshot| OpenText { text: snapshot.text.to_string(), version_id: snapshot.version_id })
    })
}

impl EditorPane {
    /// Starts the host when an open file wants it, then opens the files that are not in it yet. Cheap to call often.
    pub(crate) fn sync_host_documents(&mut self, cx: &mut Context<Self>) {
        self.start_host_if_wanted(cx);
        let Some(running) = self.host.running() else { return };
        let docs = running.docs.clone();
        let snapshots = self.host.snapshots.clone();
        for file in self.files.iter_mut().filter(|file| file.host_doc.is_none() && wants_host(file)) {
            let uri = doc_uri(&file.path);
            let language_id = host_language_id(&file.path);
            let text = file.editor.read(cx).text().clone();
            let is_dirty = file.dirty;
            let key = uri.key();
            let doc = HostDoc::prepare(&docs, &snapshots, key.clone());
            let alive = doc.alive_flag();
            let (docs_bg, snapshots_bg) = (docs.clone(), snapshots.clone());
            cx.background_executor()
                .spawn(async move { open_snapshot(&docs_bg, &snapshots_bg, uri, &language_id, text, is_dirty, key, alive) })
                .detach();
            file.host_doc = Some(doc);
        }
    }

    fn start_host_if_wanted(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.host.state, LinkState::Idle) || !self.files.iter().any(wants_host) {
            return;
        }
        self.host.state = LinkState::Preparing;
        let folders = if self.project_root.as_os_str().is_empty() { Vec::new() } else { vec![self.project_root.clone()] };
        cx.spawn(async move |this, cx| {
            let prepared = cx.background_executor().spawn(async move { prepare_config(folders) }).await;
            let _ = this.update(cx, |pane, cx| pane.finish_host_start(prepared, cx));
        })
        .detach();
    }

    fn finish_host_start(&mut self, prepared: Result<Config, String>, cx: &mut Context<Self>) {
        let config = match prepared {
            Ok(config) => config,
            Err(reason) => {
                if trace_enabled() {
                    eprintln!("extension host off: {reason}");
                }
                self.host.state = LinkState::Unavailable;
                return;
            }
        };
        let docs_cell = Arc::new(OnceLock::new());
        let mut supervisor = Supervisor::default();
        supervisor.on_host_started(restart_hook(docs_cell.clone()));
        supervisor.start(config);
        let Some(handle) = supervisor.handle() else {
            self.host.state = LinkState::Unavailable;
            return;
        };
        let docs = DocumentSync::new(handle.clone());
        docs.set_text_provider(snapshot_text_provider(self.host.snapshots.clone()));
        let _ = docs_cell.set(docs.clone());
        let formatting = Formatting::new(handle, docs.clone());
        let registry = supervisor.registry();
        self.host.state = LinkState::Running(Box::new(RunningHost { supervisor, docs, formatting, registry }));
        self.sync_host_documents(cx);
    }
}
