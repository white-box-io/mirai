use std::cell::{Cell, RefCell};
use std::path::PathBuf;

use tokio::sync::watch;

use super::store::SessionStore;
use crate::keys::ProviderChoice;
use crate::turn::History;

pub struct Session {
    pub id: String,
    pub cwd: PathBuf,
    pub history: RefCell<History>,
    pub provider: RefCell<ProviderChoice>,
    pub cancel: watch::Sender<bool>,
    pub running: Cell<bool>,
    pub store: SessionStore,
}

impl Session {
    pub fn new(id: String, cwd: PathBuf, history: History, provider: ProviderChoice, store: SessionStore) -> Self {
        let (cancel, _) = watch::channel(false);
        Self {
            id,
            cwd,
            history: RefCell::new(history),
            provider: RefCell::new(provider),
            cancel,
            running: Cell::new(false),
            store,
        }
    }
}

pub fn new_session_id(counter: u64) -> String {
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis())
        .unwrap_or_default();
    format!("ma-{millis:x}-{counter}")
}
