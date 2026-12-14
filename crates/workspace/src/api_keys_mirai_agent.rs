//! Settings → API keys: the "Mirai agent" switch on each key card. One switch per key (nvidia, nvidia-2, …);
//! the agent never moves to another key by itself.

use hub::HubCall;
use serde_json::Value;

use crate::MiraiWindow;

impl MiraiWindow {
    pub(crate) fn is_mirai_agent_on(&self, provider_id: &str) -> bool {
        self.api_keys.mirai_agent_on.get(provider_id).copied().unwrap_or(false)
    }

    pub(crate) fn read_mirai_agent_flags(&mut self) {
        let Some(rows) = self.api_keys.rows.clone() else { return };
        for row in &rows {
            let provider_id = crate::api_keys_view::text(row, "providerId");
            let on = agent::settings::mirai_agent_enabled(&provider_id);
            self.api_keys.mirai_agent_on.insert(provider_id, on);
        }
    }

    pub(crate) fn set_mirai_agent_for(&mut self, provider_id: &str, enabled: bool) {
        let provider_id = provider_id.to_string();
        self.api_keys.mirai_agent_on.insert(provider_id.clone(), enabled);
        let hub = self.hub.clone();
        tokio::spawn(async move {
            let answer = hub.call(HubCall::SetMiraiAgent { provider: provider_id.clone(), enabled, model: None }).await;
            if let Ok(answer) = answer
                && let Some(error) = answer.get("error").and_then(Value::as_str)
            {
                hub.read().notice.replace(format!("Mirai agent {provider_id}: {error}"));
            }
        });
    }
}
