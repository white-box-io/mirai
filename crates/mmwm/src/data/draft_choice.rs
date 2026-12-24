//! What a thread that does not exist yet starts on: the account, its model and thinking level, picked in the same
//! model picker as an open thread. Both windows' new thread composers use it.

use hub::{HubCall, HubHandle};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DraftChoice {
    /// None: the default account.
    pub agent_id: Option<String>,
    /// None: the account's own default model.
    pub model: Option<String>,
    pub effort: Option<String>,
}

impl DraftChoice {
    /// Another account: its model and thinking start over, since each account has its own lists.
    pub fn on_account(&self, agent_id: String) -> Self {
        if self.agent_id.as_deref() == Some(agent_id.as_str()) {
            return self.clone();
        }
        Self { agent_id: Some(agent_id), model: None, effort: None }
    }

    pub fn with_model(&self, model: String) -> Self {
        Self { model: Some(model), ..self.clone() }
    }

    pub fn with_effort(&self, effort: String) -> Self {
        Self { effort: Some(effort), ..self.clone() }
    }

    /// Gives the new thread the picked model and thinking level; the account was given when it opened.
    pub fn apply_to(&self, hub: &HubHandle, thread_id: &str) {
        if let Some(model) = self.model.clone() {
            hub.send(HubCall::ThreadSetModel { thread_id: thread_id.to_string(), model });
        }
        if let Some(effort) = self.effort.clone() {
            hub.send(HubCall::ThreadSetEffort { thread_id: thread_id.to_string(), effort });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn another_account_starts_its_model_over() {
        let picked = DraftChoice::default().on_account("codex-03".into()).with_model("gpt-5".into()).with_effort("high".into());
        assert_eq!(picked.on_account("codex-03".into()), picked);
        assert_eq!(picked.on_account("claude-01".into()), DraftChoice { agent_id: Some("claude-01".into()), model: None, effort: None });
    }
}
