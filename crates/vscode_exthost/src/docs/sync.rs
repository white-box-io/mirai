//! The open documents the host knows. The editor calls `open`, `change`, `close`; a thread of its own sends batched
//! edits after `BATCH_WINDOW`; `flush` sends them at once. After a host restart `resend_all` opens every document
//! again, with text from the editor's `TextProvider`.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Condvar, Mutex, Weak};
use std::time::{Duration, Instant};

use super::batcher::Batcher;
use super::delta::{MAX_SYNC_BYTES, OpenDocument, detect_eol, encode_added, encode_removed};
use super::model_changed::ChangeEvent;
use super::uri::DocUri;
use crate::supervisor::HostHandle;

/// The newest text and version of an open document, as the editor has it now.
pub struct OpenText {
    pub text: String,
    pub version_id: u64,
}

/// Called on the supervisor thread with a document key; must be quick and must not wait for the UI.
pub type TextProvider = Arc<dyn Fn(&str) -> Option<OpenText> + Send + Sync>;

const LONGEST_SLEEP: Duration = Duration::from_millis(200);

struct OpenDoc {
    uri: DocUri,
    language_id: String,
    version_id: u64,
    eol: &'static str,
    /// False for a document too large to synchronize: the host never sees it.
    synced: bool,
}

#[derive(Default)]
struct State {
    docs: HashMap<String, OpenDoc>,
    batcher: Batcher,
    activated: HashSet<String>,
    text_provider: Option<TextProvider>,
    buffer: Vec<u8>,
}

struct Shared {
    host: HostHandle,
    state: Mutex<State>,
    wake: Condvar,
}

#[derive(Clone)]
pub struct DocumentSync {
    shared: Arc<Shared>,
}

impl DocumentSync {
    pub fn new(host: HostHandle) -> Self {
        let shared = Arc::new(Shared { host, state: Mutex::new(State::default()), wake: Condvar::new() });
        let weak = Arc::downgrade(&shared);
        std::thread::Builder::new().name("exthost-doc-flush".into()).spawn(move || flush_loop(weak)).expect("spawn exthost flush thread");
        DocumentSync { shared }
    }

    pub fn set_text_provider(&self, provider: TextProvider) {
        self.shared.state.lock().unwrap().text_provider = Some(provider);
    }

    /// A document opened (or became visible to the host). Sends its text once.
    pub fn open(&self, uri: DocUri, language_id: &str, text: &str, version_id: u64, is_dirty: bool) {
        let key = uri.key();
        let mut state = self.shared.state.lock().unwrap();
        if state.docs.contains_key(&key) {
            return;
        }
        let synced = text.len() <= MAX_SYNC_BYTES;
        let doc = OpenDoc { uri, language_id: language_id.to_owned(), version_id, eol: detect_eol(text), synced };
        if synced {
            self.send_open(&mut state, &doc, text, is_dirty);
        }
        state.docs.insert(key, doc);
    }

    pub fn close(&self, key: &str) {
        let mut state = self.shared.state.lock().unwrap();
        state.batcher.discard(key);
        let Some(doc) = state.docs.remove(key) else { return };
        if doc.synced {
            let mut buffer = std::mem::take(&mut state.buffer);
            buffer.clear();
            encode_removed(&mut buffer, &doc.uri);
            self.shared.host.notify("ExtHostDocumentsAndEditors", "$acceptDocumentsAndEditorsDelta", buffer);
        }
    }

    /// An edit of an open document; sent within `BATCH_WINDOW` or at the next `flush`.
    pub fn change(&self, key: &str, event: ChangeEvent, is_dirty: bool) {
        let mut state = self.shared.state.lock().unwrap();
        let State { docs, batcher, .. } = &mut *state;
        let Some(doc) = docs.get_mut(key).filter(|doc| doc.synced) else { return };
        doc.version_id = event.version_id;
        batcher.push(&doc.uri, doc.eol, is_dirty, event, Instant::now());
        self.shared.wake.notify_one();
    }

    /// Sends the document's waiting edits now; call before a format.
    pub fn flush(&self, key: &str) {
        self.shared.state.lock().unwrap().batcher.flush(key, &self.shared.host);
    }

    /// The version the host will have after the waiting edits; none when the host does not have the document.
    pub fn version_id(&self, key: &str) -> Option<u64> {
        self.shared.state.lock().unwrap().docs.get(key).filter(|doc| doc.synced).map(|doc| doc.version_id)
    }

    /// Opens every document again in a new host. Documents the provider cannot answer for are dropped.
    pub fn resend_all(&self) {
        let mut state = self.shared.state.lock().unwrap();
        state.batcher.clear();
        state.activated.clear();
        let Some(provider) = state.text_provider.clone() else { return };
        let keys: Vec<String> = state.docs.iter().filter(|(_, doc)| doc.synced).map(|(key, _)| key.clone()).collect();
        for key in keys {
            let Some(open_text) = provider(&key) else {
                state.docs.remove(&key);
                continue;
            };
            let Some(mut doc) = state.docs.remove(&key) else { continue };
            doc.version_id = open_text.version_id;
            doc.eol = detect_eol(&open_text.text);
            self.send_open(&mut state, &doc, &open_text.text, false);
            state.docs.insert(key, doc);
        }
    }

    fn send_open(&self, state: &mut State, doc: &OpenDoc, text: &str, is_dirty: bool) {
        let mut buffer = std::mem::take(&mut state.buffer);
        buffer.clear();
        let document = OpenDocument { uri: &doc.uri, version_id: doc.version_id, text, language_id: &doc.language_id, is_dirty };
        encode_added(&mut buffer, &document);
        let capacity = buffer.capacity();
        self.shared.host.notify("ExtHostDocumentsAndEditors", "$acceptDocumentsAndEditorsDelta", buffer);
        state.buffer = Vec::with_capacity(capacity);
        for event in [format!("onLanguage:{}", doc.language_id), "onLanguage".to_owned()] {
            if state.activated.insert(event.clone()) {
                self.shared.host.activate_by_event(&event);
            }
        }
    }
}

fn flush_loop(weak: Weak<Shared>) {
    loop {
        let Some(shared) = weak.upgrade() else { return };
        let mut state = shared.state.lock().unwrap();
        state.batcher.flush_due(Instant::now(), &shared.host);
        let sleep = state.batcher.next_due().map_or(LONGEST_SLEEP, |due| due.saturating_duration_since(Instant::now()).min(LONGEST_SLEEP));
        drop(shared.wake.wait_timeout(state, sleep).unwrap());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::docs::model_changed::tests::insertion;
    use crate::supervisor::Command;

    fn methods(receiver: &std::sync::mpsc::Receiver<Command>) -> Vec<String> {
        receiver
            .try_iter()
            .map(|command| match command {
                Command::Notify { method, .. } => method.to_owned(),
                Command::ActivateByEvent(event) => event,
                _ => "other".to_owned(),
            })
            .collect()
    }

    #[test]
    fn open_sends_text_once_then_flush_sends_edits() {
        let (host, receiver) = HostHandle::detached();
        let sync = DocumentSync::new(host);
        let uri = DocUri::file("/a.js");
        let key = uri.key();
        sync.open(uri, "javascript", "ab", 1, false);
        sync.change(&key, insertion(2, "c", 2), true);
        sync.flush(&key);
        assert_eq!(methods(&receiver), ["$acceptDocumentsAndEditorsDelta", "onLanguage:javascript", "onLanguage", "$acceptModelChanged"]);
        assert_eq!(sync.version_id(&key), Some(2));
        sync.close(&key);
        assert_eq!(methods(&receiver), ["$acceptDocumentsAndEditorsDelta"]);
        assert_eq!(sync.version_id(&key), None);
    }

    #[test]
    fn resend_all_opens_documents_again_with_the_editors_text() {
        let (host, receiver) = HostHandle::detached();
        let sync = DocumentSync::new(host);
        sync.set_text_provider(Arc::new(|_| Some(OpenText { text: "new text".into(), version_id: 9 })));
        let uri = DocUri::file("/a.js");
        let key = uri.key();
        sync.open(uri, "javascript", "old", 1, false);
        methods(&receiver);
        sync.resend_all();
        assert_eq!(methods(&receiver), ["$acceptDocumentsAndEditorsDelta", "onLanguage:javascript", "onLanguage"]);
        assert_eq!(sync.version_id(&key), Some(9));
    }
}
