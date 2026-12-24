//! The visible editors, the active one and their selections, as the host should see them
//! (`window.activeTextEditor`). The window says what it shows; only the difference is sent, and an editor is
//! announced only once its document was sent. Selections wait `BATCH_WINDOW`, after the edits they refer to.

use std::collections::HashMap;
use std::time::Instant;

use super::batcher::BATCH_WINDOW;
use super::json::{write_number, write_string};
use super::sync::{DocumentSync, State};
use super::uri::DocUri;
use crate::supervisor::HostHandle;

/// 1-based lines and UTF-16 columns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Selection {
    pub anchor_line: usize,
    pub anchor_column: usize,
    pub active_line: usize,
    pub active_column: usize,
}

/// One editor on screen, named by its document's key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorView {
    pub key: String,
    pub selection: Selection,
}

#[derive(Default)]
pub(super) struct Editors {
    wanted: Vec<EditorView>,
    wanted_active: Option<String>,
    /// Announced editors, with the selection the host has for each.
    shown: HashMap<String, Selection>,
    active: Option<String>,
    due: Option<Instant>,
}

impl Editors {
    pub(super) fn next_due(&self) -> Option<Instant> {
        self.due
    }

    /// A new host has no editors; what the window shows stays.
    pub(super) fn forget_host(&mut self) {
        self.shown.clear();
        self.active = None;
        self.due = None;
    }
}

impl DocumentSync {
    /// What the window shows now. Cheap to call often: nothing is sent unless something differs.
    pub fn show_editors(&self, views: Vec<EditorView>, active: Option<String>) {
        let mut state = self.shared.state.lock().unwrap();
        state.editors.wanted = views;
        state.editors.wanted_active = active;
        state.sync_editors(&self.shared.host);
        if state.editors.due.is_some() {
            self.shared.wake.notify_one();
        }
    }
}

impl State {
    /// Announces and removes editors so the host matches the window, and schedules changed selections.
    pub(super) fn sync_editors(&mut self, host: &HostHandle) {
        let removed: Vec<String> = self.editors.shown.keys().filter(|key| !self.editors.wanted.iter().any(|view| view.key == **key)).cloned().collect();
        let mut added = Vec::new();
        for (column, view) in self.editors.wanted.iter().enumerate() {
            if !self.editors.shown.contains_key(&view.key) && self.docs.get(&view.key).is_some_and(|doc| doc.synced) {
                added.push((column, view.clone()));
            }
        }
        for key in &removed {
            self.editors.shown.remove(key);
        }
        for (_, view) in &added {
            self.batcher.flush(&view.key, host);
            self.editors.shown.insert(view.key.clone(), view.selection);
        }
        let active = self.editors.wanted_active.clone().filter(|key| self.editors.shown.contains_key(key));
        if !removed.is_empty() || !added.is_empty() || active != self.editors.active {
            let added: Vec<(usize, &DocUri, &EditorView)> = added.iter().map(|(column, view)| (*column, &self.docs[&view.key].uri, view)).collect();
            host.notify("ExtHostDocumentsAndEditors", "$acceptDocumentsAndEditorsDelta", encode_delta(&removed, &added, active.as_deref()));
            self.editors.active = active;
        }
        let moved = self.editors.wanted.iter().any(|view| self.editors.shown.get(&view.key).is_some_and(|sent| *sent != view.selection));
        if !moved {
            self.editors.due = None;
        } else if self.editors.due.is_none() {
            self.editors.due = Some(Instant::now() + BATCH_WINDOW);
        }
    }

    /// Takes one editor away before its document closes. It comes back if the document opens again.
    pub(super) fn withdraw_editor(&mut self, key: &str, host: &HostHandle) {
        if self.editors.shown.remove(key).is_none() {
            return;
        }
        if self.editors.active.as_deref() == Some(key) {
            self.editors.active = None;
        }
        let removed = [key.to_owned()];
        host.notify("ExtHostDocumentsAndEditors", "$acceptDocumentsAndEditorsDelta", encode_delta(&removed, &[], self.editors.active.as_deref()));
    }

    pub(super) fn send_due_selections(&mut self, now: Instant, host: &HostHandle) {
        if self.editors.due.is_none_or(|due| due > now) {
            return;
        }
        self.editors.due = None;
        for view in &self.editors.wanted {
            let Some(sent) = self.editors.shown.get_mut(&view.key).filter(|sent| **sent != view.selection) else { continue };
            *sent = view.selection;
            self.batcher.flush(&view.key, host);
            host.notify("ExtHostEditors", "$acceptEditorPropertiesChanged", encode_selection_change(&view.key, view.selection));
        }
    }
}

fn editor_id(key: &str) -> String {
    format!("mirai-editor:{key}")
}

fn write_selection(out: &mut Vec<u8>, selection: Selection) {
    out.extend_from_slice(b"{\"selectionStartLineNumber\":");
    write_number(out, selection.anchor_line);
    out.extend_from_slice(b",\"selectionStartColumn\":");
    write_number(out, selection.anchor_column);
    out.extend_from_slice(b",\"positionLineNumber\":");
    write_number(out, selection.active_line);
    out.extend_from_slice(b",\"positionColumn\":");
    write_number(out, selection.active_column);
    out.push(b'}');
}

fn encode_delta(removed: &[String], added: &[(usize, &DocUri, &EditorView)], active: Option<&str>) -> Vec<u8> {
    let mut out = b"[{\"removedEditors\":[".to_vec();
    for (index, key) in removed.iter().enumerate() {
        if index > 0 {
            out.push(b',');
        }
        write_string(&mut out, &editor_id(key));
    }
    out.extend_from_slice(b"],\"addedEditors\":[");
    for (index, (column, uri, view)) in added.iter().enumerate() {
        if index > 0 {
            out.push(b',');
        }
        out.extend_from_slice(b"{\"id\":");
        write_string(&mut out, &editor_id(&view.key));
        out.extend_from_slice(b",\"documentUri\":");
        uri.write_json(&mut out);
        out.extend_from_slice(b",\"options\":{\"tabSize\":4,\"indentSize\":4,\"originalIndentSize\":4,\"insertSpaces\":true,\"cursorStyle\":1,\"lineNumbers\":1},\"selections\":[");
        write_selection(&mut out, view.selection);
        out.extend_from_slice(b"],\"visibleRanges\":[],\"editorPosition\":");
        write_number(&mut out, column);
        out.push(b'}');
    }
    out.extend_from_slice(b"],\"newActiveEditor\":");
    match active {
        Some(key) => write_string(&mut out, &editor_id(key)),
        None => out.extend_from_slice(b"null"),
    }
    out.extend_from_slice(b"}]");
    out
}

fn encode_selection_change(key: &str, selection: Selection) -> Vec<u8> {
    let mut out = b"[".to_vec();
    write_string(&mut out, &editor_id(key));
    out.extend_from_slice(b",{\"options\":null,\"selections\":{\"selections\":[");
    write_selection(&mut out, selection);
    out.extend_from_slice(b"],\"source\":\"keyboard\"},\"visibleRanges\":null}]");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SELECTION: Selection = Selection { anchor_line: 1, anchor_column: 2, active_line: 3, active_column: 4 };

    #[test]
    fn delta_and_selection_change_have_the_host_shapes() {
        let uri = DocUri::file("/a.js");
        let view = EditorView { key: uri.key(), selection: SELECTION };
        let json: serde_json::Value = serde_json::from_slice(&encode_delta(&[], &[(0, &uri, &view)], Some(&view.key))).unwrap();
        let editor = &json[0]["addedEditors"][0];
        assert_eq!(editor["id"], json[0]["newActiveEditor"]);
        assert_eq!(editor["documentUri"]["path"], "/a.js");
        assert_eq!(editor["selections"][0]["positionLineNumber"], 3);
        let json: serde_json::Value = serde_json::from_slice(&encode_selection_change(&view.key, SELECTION)).unwrap();
        assert_eq!(json[0], "mirai-editor:file:///a.js");
        assert_eq!(json[1]["selections"]["selections"][0]["selectionStartColumn"], 2);
    }
}
