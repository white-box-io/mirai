//! Cline multi-worker profiles from `~/.mirai/agents.json`.
//!
//! Each `cline_profiles` entry becomes one worker `AgentSpec`, so several Cline
//! workers (different thinking / compaction / auto-approve) can run side by side.
//!
//! Expected shape (extra top-level keys like `providerInstances` are ignored):
//! ```json
//! {
//!   "cline_profiles": [
//!     {
//!       "id": "cline-fast",
//!       "display_name": "Cline (Fast)",
//!       "binary_path": null,
//!       "thinking": "low",
//!       "compaction": "off",
//!       "auto_approve": "ask"
//!     }
//!   ]
//! }
//! ```
//! A missing file, or a file without `cline_profiles`, is not an error: it yields
//! an empty list, so the built-in `cline_worker` fallback stays the only Cline agent.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::settings::{self, AgentSpec, Protocol};

/// Key under which Cline profiles live inside `agents.json`.
const CLINE_PROFILES_KEY: &str = "cline_profiles";

/// One Cline worker definition, as written in `agents.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClineConfig {
    /// Stable agent id, e.g. "cline-prod".
    pub id: String,
    /// Name shown in the worker list, e.g. "Cline (Production)".
    pub display_name: String,
    /// Custom Cline binary path; `None` uses the auto-detected install.
    #[serde(default)]
    pub binary_path: Option<String>,
    /// Thinking level: "none", "low", "medium", "high", "xhigh".
    #[serde(default)]
    pub thinking: Option<String>,
    /// Compaction mode: "agentic", "basic", "off".
    #[serde(default)]
    pub compaction: Option<String>,
    /// Auto-approve mode: "ask", "after-review", "always".
    #[serde(default)]
    pub auto_approve: Option<String>,
}

/// Read the Cline profiles from `~/.mirai/agents.json`.
///
/// A missing file, or a file without `cline_profiles`, returns `Ok(vec![])`.
/// Only a malformed file or a bad profile shape is an error.
pub fn load_cline_configs() -> Result<Vec<ClineConfig>> {
    let path = paths::agents_file();
    if !path.exists() {
        return Ok(Vec::new());
    }
    let text = std::fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
    parse_cline_configs(&text)
}

/// Parse the `cline_profiles` array out of agents.json text.
fn parse_cline_configs(text: &str) -> Result<Vec<ClineConfig>> {
    let root: Value = serde_json::from_str(text).context("parse agents.json")?;
    let Some(profiles) = root.get(CLINE_PROFILES_KEY) else {
        return Ok(Vec::new());
    };
    let configs: Vec<ClineConfig> =
        serde_json::from_value(profiles.clone()).context("parse cline_profiles")?;
    Ok(configs)
}

/// Turn one Cline profile into a worker `AgentSpec`.
///
/// Mirrors `settings::cline_worker_spec` for provider/protocol flags, but
/// the binary, thinking, compaction and auto-approve come from the profile.
pub fn to_agent_spec(config: &ClineConfig) -> Result<AgentSpec> {
    let script = settings::cline_script(config.binary_path.as_deref()).with_context(|| format!("{}: {}", config.id, settings::CLINE_NOT_FOUND))?;
    Ok(AgentSpec {
        id: config.id.clone(),
        provider: "cline".into(),
        display_name: config.display_name.clone(),
        command: settings::node_binary(),
        args: settings::cline_worker_args(script, config.thinking.as_deref(), config.compaction.as_deref()),
        environment: Vec::new(),
        windows_user: None,
        protocol: Protocol::Acp,
        default_model: None,
        limit: None,
        terminal_only: false,
        cline_thinking: config.thinking.clone(),
        cline_compaction: config.compaction.clone(),
        cline_auto_approve: config.auto_approve.clone(),
        cline_binary_path: config.binary_path.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_profiles_from_text() {
        let text = r#"{
            "cline_profiles": [
                {"id": "cline-fast", "display_name": "Cline (Fast)", "thinking": "low"},
                {"id": "cline-deep", "display_name": "Cline (Deep)", "compaction": "agentic"}
            ]
        }"#;
        let configs = parse_cline_configs(text).expect("parse");
        assert_eq!(configs.len(), 2);
        assert_eq!(configs[0].id, "cline-fast");
        assert_eq!(configs[0].thinking.as_deref(), Some("low"));
        assert_eq!(configs[1].compaction.as_deref(), Some("agentic"));
    }

    #[test]
    fn profile_thinking_and_compaction_become_flags() {
        let args = settings::cline_worker_args("cline.js".into(), Some("low"), Some("off"));
        assert_eq!(args, ["cline.js", "--acp", "--thinking=low", "--compaction=off"]);
        assert_eq!(settings::cline_worker_args("cline.js".into(), None, None), ["cline.js", "--acp"]);
    }

    #[test]
    fn missing_profiles_key_is_empty() {
        let configs = parse_cline_configs(r#"{"providerInstances":{}}"#).expect("parse");
        assert!(configs.is_empty());
    }
}
