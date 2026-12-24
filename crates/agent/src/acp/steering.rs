//! Hands a message to the turn that is running now, for the agents that take one.

use super::*;

/// No answer within this counts as not delivered, so the message is still sent when the turn ends.
const STEER_TIMEOUT: Duration = Duration::from_secs(60);

/// ACP agents say in their `initialize` reply that they take `_session/steering`.
pub(super) fn advertises_steering(reply: &Value) -> bool {
    reply.pointer("/_meta/steering/supported").and_then(Value::as_bool) == Some(true)
}

fn was_injected(reply: &Value) -> bool {
    reply.get("outcome").and_then(Value::as_str) == Some("injected")
}

fn codex_steer_params(session_id: &str, turn_id: &str, text: &str, attachments: &[Attachment]) -> Value {
    let mut input = vec![json!({ "type": "text", "text": text, "text_elements": [] })];
    input.extend(attachments::codex_inputs(attachments));
    json!({ "threadId": session_id, "expectedTurnId": turn_id, "input": input })
}

fn acp_steer_params(session_id: &str, text: &str, attachments: &[Attachment]) -> Value {
    let mut blocks = vec![json!({ "type": "text", "text": text })];
    blocks.extend(attachments::acp_blocks(attachments));
    json!({ "sessionId": session_id, "prompt": blocks, "_meta": { "steering": { "idleBehavior": "promptRequired" } } })
}

impl AcpConnection {
    pub fn can_steer(&self) -> bool {
        self.protocol == Protocol::Codex || self.supports_steering.load(Ordering::Relaxed)
    }

    /// True when the running turn took the message; false when it has to wait.
    pub async fn steer(&self, session_id: &str, text: &str) -> Result<bool> {
        if !self.can_steer() {
            return Ok(false);
        }
        let cwd = self.session_folder(session_id);
        let attachments = attachments::find_in(text, &cwd);
        match self.protocol {
            Protocol::Codex => {
                let Some(turn_id) = self.running_turns.lock().await.get(session_id).cloned() else { return Ok(false) };
                let params = codex_steer_params(session_id, &turn_id, text, &attachments);
                self.request_within("turn/steer", params, Some(STEER_TIMEOUT)).await?;
                Ok(true)
            }
            Protocol::Acp => {
                let params = acp_steer_params(session_id, text, &attachments);
                let reply = self.request_within("_session/steering", params, Some(STEER_TIMEOUT)).await?;
                Ok(was_injected(&reply))
            }
        }
    }

    pub(super) fn remember_session_folder(&self, session_id: &str, cwd: &str) {
        self.session_folders.lock().unwrap().insert(session_id.to_string(), cwd.to_string());
    }

    pub(super) fn forget_session_folder(&self, session_id: &str) {
        self.session_folders.lock().unwrap().remove(session_id);
    }

    /// Where relative `@path` mentions of a session are looked up.
    fn session_folder(&self, session_id: &str) -> String {
        self.session_folders.lock().unwrap().get(session_id).cloned().unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn steering_is_read_from_the_top_level_meta() {
        assert!(advertises_steering(&json!({ "_meta": { "steering": { "supported": true } } })));
        assert!(!advertises_steering(&json!({ "agentCapabilities": { "_meta": { "steering": { "supported": true } } } })));
        assert!(!advertises_steering(&json!({})));
    }

    #[::core::prelude::v1::test]
    fn only_an_injected_outcome_counts() {
        assert!(was_injected(&json!({ "outcome": "injected" })));
        assert!(!was_injected(&json!({ "outcome": "promptRequired" })));
        assert!(!was_injected(&Value::Null));
    }

    #[::core::prelude::v1::test]
    fn params_carry_the_turn_and_the_text() {
        let codex = codex_steer_params("s", "turn-1", "hi", &[]);
        assert_eq!(codex["expectedTurnId"], "turn-1");
        assert_eq!(codex["input"][0]["text"], "hi");
        let acp = acp_steer_params("s", "hi", &[]);
        assert_eq!(acp["prompt"][0]["text"], "hi");
        assert_eq!(acp["_meta"]["steering"]["idleBehavior"], "promptRequired");
    }
}
