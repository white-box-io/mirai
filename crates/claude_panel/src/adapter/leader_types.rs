use super::*;

/// A CLI that can lead from a terminal tab.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LeaderCli {
    Claude,
    Codex,
    OpenCode,
    Kiro,
    Antigravity,
    Cline,
    Freebuff,
}

impl LeaderCli {
    pub const ALL: [LeaderCli; 7] = [LeaderCli::Claude, LeaderCli::Codex, LeaderCli::OpenCode, LeaderCli::Kiro, LeaderCli::Antigravity, LeaderCli::Cline, LeaderCli::Freebuff];

    pub fn from_label(label: &str) -> Option<LeaderCli> {
        Self::ALL.into_iter().find(|cli| cli.label() == label)
    }

    pub fn label(self) -> &'static str {
        match self {
            LeaderCli::Claude => "Claude",
            LeaderCli::Codex => "Codex",
            LeaderCli::OpenCode => "OpenCode",
            LeaderCli::Kiro => "Kiro",
            LeaderCli::Antigravity => "Antigravity",
            LeaderCli::Cline => "Cline",
            LeaderCli::Freebuff => "Freebuff",
        }
    }

    /// The Mirai provider whose accounts this CLI can run as.
    fn provider(self) -> Option<&'static str> {
        match self {
            LeaderCli::Claude => None,
            LeaderCli::Codex => Some("codex"),
            LeaderCli::OpenCode => Some("opencode"),
            LeaderCli::Kiro => Some("kiro"),
            LeaderCli::Antigravity => Some("agy"),
            LeaderCli::Cline => None, // Cline uses its own built-in model configuration
            LeaderCli::Freebuff => None, // Freebuff uses its own free model
        }
    }

    /// Titles the CLI sets itself that say nothing more than its name.
    pub fn is_generic_title(self, title: &str) -> bool {
        let title = title.to_lowercase();
        let own_names: &[&str] = match self {
            LeaderCli::Claude => &["claude", "claude code"],
            LeaderCli::Codex => &["codex"],
            LeaderCli::OpenCode => &["opencode"],
            LeaderCli::Kiro => &["kiro", "kiro-cli"],
            LeaderCli::Antigravity => &["agy", "antigravity"],
            LeaderCli::Cline => &["cline"],
            LeaderCli::Freebuff => &["freebuff"],
        };
        title.is_empty() || own_names.contains(&title.as_str()) || title.ends_with(".exe")
    }
}

/// A Mirai account a leader session can run as: its data folders come in through the environment.
#[derive(Clone, Debug, PartialEq)]
pub struct LeaderAccount {
    pub id: String,
    pub label: String,
    pub environment: Vec<(String, String)>,
    /// Antigravity accounts: the Windows user the session runs as (through mirai-pty).
    pub windows_user: Option<String>,
}

/// Accounts from `~/.mirai/agents.json` for this CLI.
pub fn accounts_for(cli: LeaderCli) -> Vec<LeaderAccount> {
    let Some(provider) = cli.provider() else { return Vec::new() };
    let agents = agent::settings::load_agents().unwrap_or_default();
    agents
        .into_iter()
        .filter(|spec| spec.provider == provider)
        .map(|spec| LeaderAccount { id: spec.id, label: spec.display_name, environment: spec.environment, windows_user: spec.windows_user })
        .collect()
}

/// Cline-only launch options. Defaults: Cline's medium thinking and agentic compaction; tools run without asking,
/// like every other Mirai leader.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ClineOptions {
    /// "none" | "low" | "medium" | "high" | "xhigh"
    pub thinking: String,
    /// "agentic" | "basic" | "off"
    pub compaction: String,
    /// "ask" | "after-review" | "always"
    pub auto_approve: String,
}

impl Default for ClineOptions {
    fn default() -> Self {
        Self { thinking: "medium".into(), compaction: "agentic".into(), auto_approve: "always".into() }
    }
}

impl ClineOptions {
    /// Only the values that differ from Cline's own defaults become CLI flags.
    pub fn startup_flags(&self) -> Vec<String> {
        let mut flags = Vec::new();
        if self.thinking != "medium" {
            flags.push(format!("--thinking={}", self.thinking));
        }
        if self.compaction != "agentic" {
            flags.push(format!("--compaction={}", self.compaction));
        }
        flags
    }
}

/// Everything one leader session needs to start.
pub struct LeaderLaunch<'a> {
    pub cli: LeaderCli,
    pub account: Option<&'a LeaderAccount>,
    pub working_folder: &'a str,
    pub leader_note: &'a str,
    pub session_number: usize,
    pub scope_folder: Option<&'a str>,
    /// Claude only: the session id to start with, or to resume.
    pub claude_session: Option<&'a str>,
    /// Cline only: the session id to resume with `--id`.
    pub cline_session: Option<&'a str>,
    /// Reopen the earlier conversation instead of starting a new one.
    pub resume: bool,
    /// Cline only: thinking, compaction and auto-approve for this session. None = Cline's defaults.
    pub cline_options: Option<&'a ClineOptions>,
}
