//! Holds edits for `BATCH_WINDOW` per document and folds the ones that compose, so a burst of typing costs the host
//! one message. `flush` sends a document's edits at once; a format calls it first.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use super::model_changed::{ChangeEvent, encode_model_changed, merge_event};
use super::uri::DocUri;
use crate::supervisor::HostHandle;

pub const BATCH_WINDOW: Duration = Duration::from_millis(30);

struct PendingEdits {
    uri: DocUri,
    eol: &'static str,
    is_dirty: bool,
    due: Instant,
    events: Vec<ChangeEvent>,
}

#[derive(Default)]
pub struct Batcher {
    pending: HashMap<String, PendingEdits>,
    buffer: Vec<u8>,
}

impl Batcher {
    pub fn push(&mut self, uri: &DocUri, eol: &'static str, is_dirty: bool, event: ChangeEvent, now: Instant) {
        let entry = self.pending.entry(uri.key()).or_insert_with(|| PendingEdits { uri: uri.clone(), eol, is_dirty, due: now + BATCH_WINDOW, events: Vec::new() });
        entry.is_dirty = is_dirty;
        entry.eol = eol;
        match entry.events.last_mut() {
            Some(last) => {
                if let Err(unmerged) = merge_event(last, event) {
                    entry.events.push(unmerged);
                }
            }
            None => entry.events.push(event),
        }
    }

    pub fn discard(&mut self, key: &str) {
        self.pending.remove(key);
    }

    pub fn clear(&mut self) {
        self.pending.clear();
    }

    pub fn next_due(&self) -> Option<Instant> {
        self.pending.values().map(|entry| entry.due).min()
    }

    /// Sends the edits of one document.
    pub fn flush(&mut self, key: &str, host: &HostHandle) {
        if let Some(entry) = self.pending.remove(key) {
            self.send(entry, host);
        }
    }

    /// Sends the edits of every document whose window has passed.
    pub fn flush_due(&mut self, now: Instant, host: &HostHandle) {
        let due: Vec<String> = self.pending.iter().filter(|(_, entry)| entry.due <= now).map(|(key, _)| key.clone()).collect();
        for key in due {
            self.flush(&key, host);
        }
    }

    fn send(&mut self, entry: PendingEdits, host: &HostHandle) {
        for event in &entry.events {
            self.buffer.clear();
            encode_model_changed(&mut self.buffer, &entry.uri, event, entry.eol, entry.is_dirty);
            // The channel takes the bytes; the next message starts with a buffer of the size this one needed.
            let capacity = self.buffer.capacity();
            let bytes = std::mem::replace(&mut self.buffer, Vec::with_capacity(capacity));
            host.notify("ExtHostDocuments", "$acceptModelChanged", bytes);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::docs::model_changed::tests::insertion;
    use crate::supervisor::Command;

    fn sent_texts(receiver: &std::sync::mpsc::Receiver<Command>) -> Vec<String> {
        let mut texts = Vec::new();
        while let Ok(Command::Notify { method, args_json, .. }) = receiver.try_recv() {
            assert_eq!(method, "$acceptModelChanged");
            let json: serde_json::Value = serde_json::from_slice(&args_json).unwrap();
            texts.push(json[1]["changes"][0]["text"].as_str().unwrap().to_owned());
        }
        texts
    }

    #[test]
    fn a_burst_per_document_is_one_message() {
        let (host, receiver) = HostHandle::detached();
        let mut batcher = Batcher::default();
        let (first, second) = (DocUri::file("/a.js"), DocUri::file("/b.js"));
        let now = Instant::now();
        batcher.push(&first, "\n", true, insertion(0, "h", 1), now);
        batcher.push(&second, "\n", true, insertion(0, "z", 1), now);
        batcher.push(&first, "\n", true, insertion(1, "i", 2), now);
        batcher.flush(&first.key(), &host);
        assert_eq!(sent_texts(&receiver), ["hi"]);
        batcher.flush_due(now + Duration::from_millis(29), &host);
        assert!(sent_texts(&receiver).is_empty());
        batcher.flush_due(now + BATCH_WINDOW, &host);
        assert_eq!(sent_texts(&receiver), ["z"]);
        assert!(batcher.next_due().is_none());
    }

    #[test]
    fn edits_that_do_not_compose_are_sent_in_order() {
        let (host, receiver) = HostHandle::detached();
        let mut batcher = Batcher::default();
        let uri = DocUri::file("/a.js");
        let now = Instant::now();
        batcher.push(&uri, "\n", true, insertion(0, "a", 1), now);
        batcher.push(&uri, "\n", true, insertion(50, "b", 2), now);
        batcher.flush(&uri.key(), &host);
        assert_eq!(sent_texts(&receiver), ["a", "b"]);
    }
}
