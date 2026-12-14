//! Reads agent accounts from `~/.mirai/agents.json`. Same shape as T3's `settings.json`,
//! so an entry can be copied between the two apps by hand.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;

mod types;
pub use types::*;
mod load;
pub use load::*;
mod mirai_agent;
pub use mirai_agent::*;
mod worker_specs;
pub use worker_specs::*;
mod launch;
pub use launch::*;
#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn dummy_agent(id: &str, provider: &str) -> AgentSpec {
        AgentSpec {
            id: id.into(),
            provider: provider.into(),
            display_name: id.into(),
            command: "dummy".into(),
            args: Vec::new(),
            environment: Vec::new(),
            windows_user: None,
            protocol: Protocol::Acp,
            default_model: None,
            limit: None,
            terminal_only: false,
            cline_thinking: None,
            cline_compaction: None,
            cline_auto_approve: None,
            cline_binary_path: None,
        }
    }

    #[test]
    fn agent_spec_serde_round_trip_keeps_cline_fields() {
        let mut spec = dummy_agent("cline-worker", "cline");
        spec.cline_thinking = Some("high".into());
        spec.cline_compaction = Some("agentic".into());
        spec.cline_auto_approve = Some("always".into());
        spec.cline_binary_path = Some(r"C:\custom\cline".into());
        let json = serde_json::to_string(&spec).expect("serialize");
        assert!(json.contains(r#""cline_thinking":"high""#));
        let back: AgentSpec = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back.cline_thinking.as_deref(), Some("high"));
        assert_eq!(back.cline_compaction.as_deref(), Some("agentic"));
        assert_eq!(back.cline_auto_approve.as_deref(), Some("always"));
        assert_eq!(back.cline_binary_path.as_deref(), Some(r"C:\custom\cline"));
    }

    #[test]
    fn find_program_takes_a_known_path_then_falls_back_to_the_bare_name() {
        let folder = std::env::temp_dir().join(format!("mirai-find-program-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let tool = folder.join("tool.exe");
        std::fs::write(&tool, "").unwrap();
        assert_eq!(find_program("tool", &[folder.join("missing.exe"), tool.clone()], None), tool.to_string_lossy());
        assert_eq!(find_program("mirai-no-such-tool", &[folder.join("missing.exe")], Some("no-such-package/bin/x.exe")), "mirai-no-such-tool.exe");
        assert!(program_exists(&tool.to_string_lossy()));
        assert!(!program_exists("mirai-no-such-tool.exe"));
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn agent_spec_skips_none_cline_fields() {
        let json = serde_json::to_string(&dummy_agent("opencode-1", "opencode")).expect("serialize");
        assert!(!json.contains("cline_thinking"));
        assert!(!json.contains("cline_compaction"));
        assert!(!json.contains("cline_auto_approve"));
        assert!(!json.contains("cline_binary_path"));
    }
}
