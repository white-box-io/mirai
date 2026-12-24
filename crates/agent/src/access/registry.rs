//! The access of every live session. Session ids are unique across agents, so one table serves all
//! connections, and a change applies at once without waking an agent.

use super::SessionAccess;
use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard};

static SESSIONS: Mutex<BTreeMap<String, SessionAccess>> = Mutex::new(BTreeMap::new());

fn sessions() -> MutexGuard<'static, BTreeMap<String, SessionAccess>> {
    SESSIONS.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn set_session_access(session_id: &str, access: SessionAccess) {
    sessions().insert(session_id.to_string(), access);
}

/// Full access for a session nobody set up.
pub fn session_access(session_id: &str) -> SessionAccess {
    sessions().get(session_id).cloned().unwrap_or_default()
}

pub fn forget_session_access(session_id: &str) {
    sessions().remove(session_id);
}
