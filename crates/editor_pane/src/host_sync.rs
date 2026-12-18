//! Keeps the host's copy of an open file in step with the editor. The editor reports every change as byte
//! ranges (`InputEditsEvent`); each one becomes a host change event and a step in the snapshot.

use super::*;

use gpui_component::input::InputEditsEvent;
use vscode_exthost::docs::model_changed::ChangeEvent;

use crate::host_edits::apply_edit;

impl EditorPane {
    pub(crate) fn on_host_edits(&mut self, editor_id: EntityId, event: &InputEditsEvent) {
        let Some(running) = self.host.running() else { return };
        let Some(file) = self.files.iter_mut().find(|file| file.editor.entity_id() == editor_id) else { return };
        let Some(key) = file.host_doc.as_ref().map(|doc| doc.key.clone()) else { return };
        let drifted = {
            let Ok(mut snapshots) = self.host.snapshots.write() else { return };
            let Some(snapshot) = snapshots.get_mut(&key) else {
                file.host_doc = None;
                return;
            };
            event.edits().iter().any(|(edit, after)| {
                let new_text = after.slice(edit.start_byte..edit.new_end_byte).to_string();
                let Some(change) = apply_edit(snapshot, edit.start_byte, edit.old_end_byte, &new_text) else { return true };
                let change_event = ChangeEvent { version_id: snapshot.version_id, is_undoing: false, is_redoing: false, changes: vec![change] };
                running.docs.change(&key, change_event, true);
                false
            })
        };
        if drifted {
            // The next sync opens the file again with the editor's real text.
            file.host_doc = None;
        }
    }
}
