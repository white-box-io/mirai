//! All OpenCode accounts in ONE `opencode acp` process (one ~250 MB process instead of ten).
//! Each account becomes its own provider (named after its agent id) with that account's own key,
//! so every account still uses its own limit. Tested 2026-11-21: `_Memory/research/2026-11-21-shared-opencode.md`.

use serde_json::{json, Value};
use std::path::PathBuf;

use crate::settings::AgentSpec;

const INFERENCE_URL: &str = "https://opencode.ai/zen/v1";
const DEFAULT_MODEL: &str = "deepseek-v4.1-flash-free";
const FREE_MODELS: [&str; 11] = [
    "big-pickle",
    "beam-free",
    "deepseek-v4.1-flash-free",
    "flint-40b-free",
    "hy4-flash-free",
    "iceman-free",
    "longcat-2.5-free",
    "mimo-v2.6-flash-free",
    "nemotron-3.5-lightning-free",
    "nemotron-3.5-super-vl-free",
    "tidepool-alpha-free",
];

/// An OpenCode account that is logged in with an API key can join the shared process.
pub fn can_share(spec: &AgentSpec) -> bool {
    spec.provider == "opencode" && spec.windows_user.is_none() && account_key(spec).is_some()
}

/// Models of this account start with this prefix, e.g. `opencode-03/`.
pub fn model_prefix(spec: &AgentSpec) -> String {
    format!("{}/", spec.id)
}

pub fn default_model(spec: &AgentSpec) -> String {
    format!("{}{DEFAULT_MODEL}", model_prefix(spec))
}

/// The process spec: the first member's, plus every member as its own provider.
pub fn process_spec(members: &[AgentSpec]) -> AgentSpec {
    let mut spec = members[0].clone();
    spec.id = "opencode-shared".into();
    spec.environment.push(("OPENCODE_CONFIG_CONTENT".into(), config_content(members)));
    spec
}

fn config_content(members: &[AgentSpec]) -> String {
    let models: serde_json::Map<String, Value> = FREE_MODELS.iter().map(|model| (model.to_string(), json!({ "name": model }))).collect();
    let providers: serde_json::Map<String, Value> = members
        .iter()
        .filter_map(|member| {
            let provider = json!({
                "npm": "@ai-sdk/openai-compatible",
                "name": member.display_name,
                "options": { "baseURL": INFERENCE_URL, "apiKey": account_key(member)? },
                "models": models,
            });
            Some((member.id.clone(), provider))
        })
        .collect();
    json!({ "provider": providers }).to_string()
}

/// `opencode.key` from the account's auth.json (folder from its XDG_DATA_HOME). Never logged.
fn account_key(spec: &AgentSpec) -> Option<String> {
    let data_home = spec.environment.iter().find(|(name, _)| name == "XDG_DATA_HOME").map(|(_, value)| value.clone())?;
    let auth_path = PathBuf::from(data_home).join("opencode").join("auth.json");
    let auth: Value = serde_json::from_str(&std::fs::read_to_string(auth_path).ok()?).ok()?;
    let login = auth.get("opencode")?;
    (login.get("type")?.as_str()? == "api").then(|| login.get("key")?.as_str().map(String::from))?
}
