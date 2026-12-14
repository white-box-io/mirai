//! Saves the history on a background thread, once changes have been quiet for a moment.
//! Dropping the saver writes the last pending change and waits for it.

use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::Duration;

use super::{Visit, write_atomic};

const QUIET_BEFORE_SAVE: Duration = Duration::from_secs(2);

pub(super) struct HistorySaver {
    sender: Option<Sender<Vec<Visit>>>,
    worker: Option<JoinHandle<()>>,
}

fn write_history(history: &[Visit]) {
    if let Ok(text) = serde_json::to_string(history) {
        write_atomic("history.json", &text);
    }
}

fn run_saver(receiver: mpsc::Receiver<Vec<Visit>>) {
    while let Ok(mut latest) = receiver.recv() {
        loop {
            match receiver.recv_timeout(QUIET_BEFORE_SAVE) {
                Ok(newer) => latest = newer,
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => {
                    write_history(&latest);
                    return;
                }
            }
        }
        write_history(&latest);
    }
}

impl HistorySaver {
    pub(super) fn start() -> Self {
        let (sender, receiver) = mpsc::channel();
        let worker = std::thread::Builder::new().name("browser-history-saver".into()).spawn(move || run_saver(receiver)).ok();
        Self { sender: Some(sender), worker }
    }

    pub(super) fn save_soon(&self, history: &[Visit]) {
        if let Some(sender) = &self.sender {
            let _ = sender.send(history.to_vec());
        }
    }
}

impl Drop for HistorySaver {
    fn drop(&mut self) {
        self.sender = None;
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
