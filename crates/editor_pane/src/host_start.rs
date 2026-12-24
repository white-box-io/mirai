//! Links the editor to the app's one extension host (`vscode_exthost::app_host`, started by the window when an
//! installed extension has code) and sends every eligible open file to it. Without a host the editor keeps using
//! its own formatters. When the host is started again (an extension was installed), every file is sent again.

use super::*;

use vscode_exthost::app_host::{Linked, app_host};

use crate::host_edits::{doc_uri, host_language_id, is_host_language};
use crate::host_link::{HostDoc, LinkState, RunningHost, open_snapshot};

/// A real text file the user can edit, small enough to sync.
pub(crate) fn is_host_eligible(file: &OpenFile) -> bool {
    !file.read_only && !file.loading && !file.large_readonly && !file.very_large && !file.is_media() && !file.markdown_view
}

/// Every editable file goes to the host, as in VS Code: linters, language servers and AI extensions read them.
/// Files in Prettier's languages always did; the rest go once an extension other than Prettier is running.
fn wants_host(file: &OpenFile, any_language: bool) -> bool {
    is_host_eligible(file) && (any_language || is_host_language(&host_language_id(&file.path)))
}

impl EditorPane {
    /// Links to the host when it runs, then opens the files that are not in it yet. Cheap to call often.
    pub(crate) fn sync_host_documents(&mut self, cx: &mut Context<Self>) {
        self.follow_app_host();
        let Some(running) = self.host.running() else { return };
        let docs = running.docs.clone();
        let snapshots = self.host.snapshots.clone();
        let any_language = running.linked.shared.lock().map(|shared| !shared.commands.is_empty()).unwrap_or(false) || running.registry.lock().is_ok_and(|registry| registry.has_any_providers());
        let mut opened_any = false;
        for file in self.files.iter_mut().filter(|file| file.host_doc.is_none() && wants_host(file, any_language)) {
            opened_any = true;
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
        if opened_any {
            self.report_host_editors(cx);
        }
    }

    /// Takes the app's host, or a newer one after a restart; a new host gets every file again.
    fn follow_app_host(&mut self) {
        let current = app_host().linked();
        let held = self.host.running().map(|running| running.linked.generation);
        match (current, held) {
            (Some(linked), Some(generation)) if linked.generation == generation => {}
            (Some(linked), _) => {
                for file in &mut self.files {
                    file.host_doc = None;
                }
                self.host.state = LinkState::Running(Box::new(running_host(linked)));
            }
            (None, Some(_)) => {
                for file in &mut self.files {
                    file.host_doc = None;
                }
                self.host.state = LinkState::Idle;
            }
            (None, None) => {}
        }
    }
}

fn running_host(linked: Linked) -> RunningHost {
    RunningHost { docs: linked.docs.clone(), formatting: linked.formatting.clone(), registry: linked.registry.clone(), linked }
}
