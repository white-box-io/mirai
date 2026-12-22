//! "Sign in needed" for the composer: which threads and accounts must log in, and the click that starts it.

use agent::login_needed::{is_login_error, status_needs_sign_in};
use agent::pool::AgentSlot;
use agent::thread::Thread;
use gpui_kit::*;
use hub::HubHandle;

/// The thread's account failed to open a session because it is not logged in.
pub(crate) fn thread_needs_sign_in(thread: &Thread, slot: &AgentSlot) -> bool {
    if thread.session_id.is_some() || thread.session_opening {
        return false;
    }
    thread.session_error.as_deref().is_some_and(is_login_error) || slot_needs_sign_in(slot)
}

pub(crate) fn slot_needs_sign_in(slot: &AgentSlot) -> bool {
    slot.status.lock().map(|status| status_needs_sign_in(&status)).unwrap_or(false)
}

/// Opens the account's own login in a terminal tab; with no known login, opens Settings → Accounts.
pub(crate) fn start_sign_in(agent_id: &str, hub: &HubHandle, window: &mut Window, cx: &mut App) {
    if !agent::accounts::has_login(agent_id) {
        window.dispatch_action(Box::new(crate::keymap::OpenAccounts), cx);
        return;
    }
    let notice = match agent::accounts::login_for(agent_id).and_then(|account| agent::accounts::open_login(&account, agent::login_launch::LoginMethod::Automatic)) {
        Ok(()) => format!("{agent_id} · log in in the new tab, then press Restart in Accounts"),
        Err(error) => format!("{agent_id} login failed: {error:#}"),
    };
    hub.read().notice.replace(notice);
}
