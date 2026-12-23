//! Format Document and format on save through the extension host (Prettier by default). The host call runs off the
//! UI thread; the answer is applied as one undoable edit, and only when the text is still the version that was
//! formatted. When the host cannot do it, the caller's own formatter runs instead.

use super::*;

use std::sync::mpsc::RecvTimeoutError;

use exthost_bridge::{Formatter as BridgeFormatter, TextEdit as BridgeEdit, minimal_byte_edits, pick_formatter};
use vscode_exthost::docs::uri::DocUri;
use vscode_exthost::features::formatting::{Formatting, FormattingOptions, Range as HostRange, TextEdit as HostEdit};
use vscode_exthost::features::registry::FormatterKind;

use crate::host_edits::{doc_uri, host_language_id, map_offset, reply_is_current, single_replacement};
use crate::host_link::trace_enabled;

/// The host call times out itself after 3 s; this only stops a thread from waiting for ever.
const REPLY_WAIT: Duration = Duration::from_secs(5);

#[derive(Clone, Copy)]
pub(crate) enum FormatPurpose {
    /// The Format Document command: the tab stays unsaved.
    Command,
    /// After a save: the formatted text is written to disk too.
    AfterSave,
    /// Format Selection or format on paste: only these lines (0-based, end included).
    Lines(u32, u32),
}

struct HostFormatJob {
    formatting: Formatting,
    uri: DocUri,
    provider_handle: u64,
    options: FormattingOptions,
    version_id: u64,
    /// Some: a range formatter formats only this range.
    range: Option<HostRange>,
}

struct HostReply {
    edits: Result<Vec<BridgeEdit>, String>,
    rpc: Duration,
}

fn bridge_edit(edit: &HostEdit) -> BridgeEdit {
    BridgeEdit {
        start_line: edit.range.start.line,
        start_character: edit.range.start.character,
        end_line: edit.range.end.line,
        end_character: edit.range.end.character,
        new_text: edit.text.clone(),
    }
}

/// Runs on a background thread: asks the host and waits for the edits.
fn request_edits(job: HostFormatJob) -> HostReply {
    let started = Instant::now();
    let receiver = match job.range {
        Some(range) => job.formatting.format_range(job.provider_handle, &job.uri, range, job.options, job.version_id),
        None => job.formatting.format_document(job.provider_handle, &job.uri, job.options, job.version_id),
    };
    let edits = match receiver.recv_timeout(REPLY_WAIT) {
        Ok(Ok(edits)) => Ok(edits.iter().map(bridge_edit).collect()),
        Ok(Err(error)) => Err(format!("{error:#}")),
        Err(RecvTimeoutError::Timeout) => Err("the formatter did not answer in time".to_string()),
        Err(RecvTimeoutError::Disconnected) => Err("the extension host went away".to_string()),
    };
    HostReply { edits, rpc: started.elapsed() }
}

impl EditorPane {
    /// True when the host took the job (its answer arrives later). False: use the old formatter now.
    pub(crate) fn format_via_host(&mut self, editor_id: EntityId, purpose: FormatPurpose, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(job) = self.prepare_host_job(editor_id, purpose, cx) else { return false };
        let requested_version = job.version_id;
        let started = Instant::now();
        cx.spawn_in(window, async move |this, cx| {
            let reply = cx.background_executor().spawn(async move { request_edits(job) }).await;
            let _ = this.update_in(cx, |pane, window, cx| pane.finish_host_format(editor_id, purpose, requested_version, started, reply, window, cx));
        })
        .detach();
        true
    }

    /// None when the host is not running, has no formatter for the file, or does not hold the editor's text.
    fn prepare_host_job(&mut self, editor_id: EntityId, purpose: FormatPurpose, cx: &mut Context<Self>) -> Option<HostFormatJob> {
        let range = match purpose {
            FormatPurpose::Lines(first, last) => Some(crate::format_selection::host_line_range(first, last)),
            _ => None,
        };
        let kind = if range.is_some() { FormatterKind::Range } else { FormatterKind::Document };
        self.sync_host_documents(cx);
        let running = self.host.running().filter(|running| running.linked.is_running())?;
        let file = self.files.iter().find(|file| file.editor.entity_id() == editor_id)?;
        let key = file.host_doc.as_ref()?.key.clone();
        let uri = doc_uri(&file.path);
        if key != uri.key() || formatter::format_off(&file.path) {
            return None;
        }
        let provider_handle = {
            let registry = running.registry.lock().ok()?;
            let found = registry.formatters_for(kind, &host_language_id(&file.path), "file", &uri.path);
            let candidates: Vec<BridgeFormatter> = found.into_iter().map(|formatter| BridgeFormatter { extension_id: formatter.extension_id, display_name: formatter.display_name.unwrap_or_default(), handle: formatter.handle }).collect();
            pick_formatter(&candidates, None)?.handle
        };
        let formatting = running.formatting.clone();
        let editor_text = file.editor.read(cx).text().clone();
        let in_step = self.host.snapshots.read().ok()?.get(&key).is_some_and(|snapshot| snapshot.text == editor_text);
        if !in_step {
            self.drop_host_doc(editor_id);
            return None;
        }
        let options = FormattingOptions { tab_size: self.tab_size as u32, insert_spaces: true };
        let version_id = self.host.version_of(&key)?;
        Some(HostFormatJob { formatting, uri, provider_handle, options, version_id, range })
    }

    /// The host's copy of this file drifted from the editor: forget it; the next sync opens it again.
    fn drop_host_doc(&mut self, editor_id: EntityId) {
        if let Some(file) = self.files.iter_mut().find(|file| file.editor.entity_id() == editor_id) {
            file.host_doc = None;
        }
    }

    fn finish_host_format(&mut self, editor_id: EntityId, purpose: FormatPurpose, requested_version: u64, started: Instant, reply: HostReply, window: &mut Window, cx: &mut Context<Self>) {
        let Some(key) = self.files.iter().find(|file| file.editor.entity_id() == editor_id).and_then(|file| file.host_doc.as_ref()).map(|doc| doc.key.clone()) else { return };
        if !reply_is_current(requested_version, self.host.version_of(&key)) {
            return;
        }
        let edits = match reply.edits {
            Ok(edits) => edits,
            Err(message) => {
                if trace_enabled() {
                    eprintln!("host format failed, using the old formatter: {message}");
                }
                self.format_without_host(editor_id, purpose, window, cx);
                return;
            }
        };
        let apply_started = Instant::now();
        let changed = self.apply_host_edits(editor_id, &edits, window, cx);
        if changed && matches!(purpose, FormatPurpose::AfterSave) {
            self.persist_host_formatted(editor_id, cx);
        }
        if trace_enabled() {
            eprintln!("format took {:.1} ms (rpc {:.1}, apply {:.1})", millis(started.elapsed()), millis(reply.rpc), millis(apply_started.elapsed()));
        }
    }

    /// The edits as one replacement, so Ctrl+Z undoes the whole format. The cursor keeps its place in the text.
    pub(crate) fn apply_host_edits(&mut self, editor_id: EntityId, edits: &[BridgeEdit], window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(editor) = self.files.iter().find(|file| file.editor.entity_id() == editor_id).map(|file| file.editor.clone()) else { return false };
        let text = editor.read(cx).value().to_string();
        let byte_edits = minimal_byte_edits(&text, edits);
        let Some((range, replacement)) = single_replacement(&text, &byte_edits) else { return false };
        let cursor = map_offset(editor.read(cx).cursor(), &byte_edits);
        editor.update(cx, |state, cx| {
            state.set_selected_range(range, cx);
            state.replace(replacement, window, cx);
            state.set_selected_range(cursor..cursor, cx);
        });
        self.color_brackets(editor_id, cx);
        true
    }

    /// The host could not format: run the formatter the editor had before the host.
    pub(crate) fn format_without_host(&mut self, editor_id: EntityId, purpose: FormatPurpose, window: &mut Window, cx: &mut Context<Self>) {
        match purpose {
            FormatPurpose::Command => {
                if self.files.get(self.active).is_some_and(|file| file.editor.entity_id() == editor_id) {
                    self.format_document_without_host(window, cx);
                }
            }
            FormatPurpose::AfterSave => {
                let Some(file) = self.files.iter().find(|file| file.editor.entity_id() == editor_id) else { return };
                let (path, text) = (file.path.clone(), file.editor.read(cx).value().to_string());
                self.format_after_save_without_host(editor_id, path, text, window, cx);
            }
            FormatPurpose::Lines(first, last) => self.format_lines_with_server(editor_id, first, last, window, cx),
        }
    }
}

fn millis(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}
