use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Protocol {
    Acp,
    Codex,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentSpec {
    pub id: String,
    pub provider: String,
    pub display_name: String,
    pub command: String,
    pub args: Vec<String>,
    pub environment: Vec<(String, String)>,
    /// Run as this local Windows user (Antigravity accounts: one Google login per user).
    pub windows_user: Option<String>,
    pub protocol: Protocol,
    /// Model picked for new threads (cheap, fast default per provider).
    pub default_model: Option<String>,
    /// From limit tracking (`providerLimits`): when this account can work again, and why it stopped.
    pub limit: Option<AccountLimit>,
    /// Terminal area only: never auto-picked or spawned as a background worker. Still
    /// selectable directly from the terminal UI (e.g. Freebuff, which runs a terminal TUI).
    pub terminal_only: bool,
    /// Cline thinking level: "none", "low", "medium", "high", "xhigh".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cline_thinking: Option<String>,
    /// Cline compaction mode: "agentic", "basic", "off".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cline_compaction: Option<String>,
    /// Cline auto-approve mode: "ask", "after-review", "always".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cline_auto_approve: Option<String>,
    /// Override for the default Cline binary path.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cline_binary_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccountLimit {
    pub reset_at: String,
    pub message: String,
}
