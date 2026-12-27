//! What the picker shows, copied out of the hub: every agent with its accounts, and the thread's models.

use hub::HubHandle;

use crate::session_chips::short_account_name;

pub(super) struct Account {
    pub id: String,
    pub name: String,
    pub provider: String,
    pub limited: bool,
    /// When the limit ends, as the agent said it.
    pub limit_reset: Option<String>,
    pub needs_sign_in: bool,
}

impl Account {
    pub fn is_ready(&self) -> bool {
        !self.limited && !self.needs_sign_in
    }

    /// The word under the account's name.
    pub fn state_word(&self) -> &'static str {
        if self.needs_sign_in {
            "sign in"
        } else if self.limited {
            "at limit"
        } else {
            "ready"
        }
    }

    /// The state word, with the reset time of a limit when the agent gave one.
    pub fn state_line(&self) -> String {
        let word = self.state_word();
        match self.limit_reset.as_deref().filter(|reset| !reset.is_empty() && !self.needs_sign_in) {
            Some(reset) => format!("{word} · {reset}"),
            None => word.to_string(),
        }
    }

    /// "Claude 02" is "02" beside the agent's own name; a name without a number stays whole.
    pub fn short_name(&self) -> String {
        let last = self.name.rsplit(' ').next().unwrap_or_default();
        let is_number = !last.is_empty() && last.chars().all(|letter| letter.is_ascii_digit());
        if is_number { last.to_string() } else { self.name.clone() }
    }
}

pub(super) struct AgentGroup {
    pub provider: String,
    pub accounts: Vec<Account>,
}

pub(super) struct ThreadModels {
    pub current_agent_id: String,
    pub current_provider: String,
    pub models: Vec<(String, String)>,
    pub notes: Vec<(String, String)>,
    pub model: Option<String>,
    pub has_session: bool,
    pub efforts: Vec<String>,
    pub effort: Option<String>,
    pub running: bool,
    pub session_error: Option<String>,
    pub needs_sign_in: bool,
}

impl ThreadModels {
    pub fn effort_index(&self) -> Option<usize> {
        self.efforts.iter().position(|level| Some(level) == self.effort.as_ref())
    }
}

/// Models whose id or name contains the lowercase `query`; all of them for an empty query.
pub(super) fn matching_models<'a>(models: &'a [(String, String)], query: &str) -> Vec<&'a (String, String)> {
    models.iter().filter(|(id, name)| query.is_empty() || id.to_lowercase().contains(query) || name.to_lowercase().contains(query)).collect()
}

/// The thread's own account also needs sign-in when its session open failed for a login.
pub(super) fn mark_current_sign_in(groups: &mut [AgentGroup], data: &ThreadModels) {
    if !data.needs_sign_in {
        return;
    }
    for account in groups.iter_mut().flat_map(|group| group.accounts.iter_mut()) {
        if account.id == data.current_agent_id {
            account.needs_sign_in = true;
        }
    }
}

pub(super) fn agent_groups(hub: &HubHandle) -> Vec<AgentGroup> {
    let hub = hub.read();
    let mut groups: Vec<AgentGroup> = Vec::new();
    for slot in hub.pool.all_agents().iter() {
        let account = Account {
            id: slot.spec.id.clone(),
            name: short_account_name(&slot.spec.display_name),
            provider: slot.spec.provider.clone(),
            limited: slot.status.lock().map(|status| status.limit.is_some()).unwrap_or(false),
            limit_reset: slot.status.lock().ok().and_then(|status| status.limit.as_ref().map(|limit| limit.reset_at.clone())),
            needs_sign_in: crate::sign_in_needed::slot_needs_sign_in(slot),
        };
        match groups.iter_mut().find(|group| group.provider == account.provider) {
            Some(group) => group.accounts.push(account),
            None => groups.push(AgentGroup { provider: account.provider.clone(), accounts: vec![account] }),
        }
    }
    groups
}

pub(super) fn thread_models(hub: &HubHandle, thread_id: &str) -> Option<ThreadModels> {
    let hub = hub.read();
    let thread = hub.thread(thread_id)?;
    let slot = hub.pool.agent(thread.agent_index);
    Some(ThreadModels {
        needs_sign_in: crate::sign_in_needed::thread_needs_sign_in(thread, &slot),
        current_agent_id: slot.spec.id.clone(),
        current_provider: slot.spec.provider.clone(),
        models: thread.models.clone(),
        notes: thread.model_notes.clone(),
        model: thread.model.clone().or_else(|| thread.wanted_model.clone()),
        has_session: thread.session_id.is_some(),
        efforts: thread.efforts.clone(),
        effort: thread.effort.clone(),
        running: thread.state == agent::thread::ThreadState::Running,
        session_error: thread.session_error.clone().filter(|_| !thread.session_opening),
    })
}

/// What a thread started now would show: the picked account (else the default one) with the lists its last
/// session had, and the picked model and thinking level.
pub(super) fn draft_models(hub: &HubHandle, choice: &mmwm::data::draft_choice::DraftChoice) -> ThreadModels {
    let hub = hub.read();
    let agent_index = choice.agent_id.as_deref().and_then(|agent_id| hub.pool.index_of(agent_id)).unwrap_or(hub.default_agent);
    let slot = hub.pool.agent(agent_index);
    let cached = agent::model_cache::lookup(&slot.spec.id).unwrap_or_default();
    ThreadModels {
        needs_sign_in: crate::sign_in_needed::slot_needs_sign_in(&slot),
        current_agent_id: slot.spec.id.clone(),
        current_provider: slot.spec.provider.clone(),
        models: cached.models,
        notes: cached.model_notes,
        model: choice.model.clone(),
        has_session: false,
        efforts: cached.efforts,
        effort: choice.effort.clone(),
        running: false,
        session_error: None,
    }
}

/// The account shown: the picked one, else the thread's own, else the agent's first.
pub(super) fn shown_account(group: Option<&AgentGroup>, picked: Option<&String>, current: &str) -> String {
    let accounts = group.map(|group| group.accounts.as_slice()).unwrap_or_default();
    let known = |id: &str| accounts.iter().any(|account| account.id == id);
    match picked.filter(|id| known(id)) {
        Some(id) => id.clone(),
        None if known(current) => current.to_string(),
        None => accounts.first().map(|account| account.id.clone()).unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account(id: &str, name: &str, limited: bool, needs_sign_in: bool) -> Account {
        Account { id: id.into(), name: name.into(), provider: "claude".into(), limited, limit_reset: None, needs_sign_in }
    }

    #[::core::prelude::v1::test]
    fn models_are_found_by_id_or_name() {
        let list = vec![("gpt-5".to_string(), "GPT 5".to_string()), ("claude-opus".into(), "Opus".into())];
        assert_eq!(matching_models(&list, "").len(), 2);
        assert_eq!(matching_models(&list, "opus").len(), 1);
        assert_eq!(matching_models(&list, "gpt 5").len(), 1);
        assert!(matching_models(&list, "zzz").is_empty());
    }

    #[::core::prelude::v1::test]
    fn accounts_say_their_number_and_state() {
        assert_eq!(account("a", "Claude 02", false, false).short_name(), "02");
        assert_eq!(account("a", "kiro", false, false).short_name(), "kiro");
        assert_eq!(account("a", "Claude 02", true, true).state_word(), "sign in");
        assert_eq!(account("a", "Claude 02", true, false).state_word(), "at limit");
    }

    #[::core::prelude::v1::test]
    fn the_threads_own_account_shows_until_you_pick() {
        let group = AgentGroup { provider: "claude".into(), accounts: vec![account("a", "Claude 01", false, false), account("b", "Claude 02", false, false)] };
        assert_eq!(shown_account(Some(&group), None, "b"), "b");
        assert_eq!(shown_account(Some(&group), Some(&"a".into()), "b"), "a");
        assert_eq!(shown_account(Some(&group), None, "codex"), "a");
        assert_eq!(shown_account(None, None, "b"), "");
    }
}
