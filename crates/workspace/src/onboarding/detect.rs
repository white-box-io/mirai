//! Which of Mirai's agents are on this computer and signed in, for the agents step and the ring.

use agent::settings::{find_program, program_exists};
use hub::HubHandle;
use std::sync::atomic::Ordering;

pub(super) struct Family {
    pub key: &'static str,
    pub name: &'static str,
    pub setup_url: &'static str,
    providers: &'static [&'static str],
    binary: fn() -> String,
}

fn qoder_binary() -> String {
    find_program("qoder", &[], None)
}

fn cline_binary() -> String {
    find_program("cline", &[], None)
}

/// Mirai's agents, in ring order.
pub(super) const FAMILIES: [Family; 7] = [
    Family { key: "claude", name: "Claude", setup_url: "https://docs.claude.com/en/docs/claude-code/setup", providers: &["claude"], binary: agent::settings::claude_binary },
    Family { key: "codex", name: "Codex", setup_url: "https://developers.openai.com/codex/cli", providers: &["codex"], binary: agent::settings::codex_binary },
    Family { key: "antigravity", name: "Antigravity", setup_url: "https://antigravity.google", providers: &["agy", "antigravity"], binary: agent::settings::agy_binary },
    Family { key: "opencode", name: "OpenCode", setup_url: "https://opencode.ai/docs", providers: &["opencode", "mirai-opencode"], binary: agent::settings::opencode_binary },
    Family { key: "qoder", name: "Qoder", setup_url: "https://qoder.com", providers: &["qoder"], binary: qoder_binary },
    Family { key: "kiro", name: "Kiro", setup_url: "https://kiro.dev/cli", providers: &["kiro"], binary: agent::settings::kiro_binary },
    Family { key: "cline", name: "Cline", setup_url: "https://cline.bot", providers: &["cline"], binary: cline_binary },
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum AgentState {
    /// Has an account in Mirai that is switched on.
    Connected,
    /// The program is here but Mirai has no account for it yet.
    NeedsSignIn,
    NotInstalled,
    /// Every account of it is switched off.
    Disabled,
}

pub(super) struct AgentRow {
    pub family: &'static Family,
    pub state: AgentState,
    pub agent_ids: Vec<String>,
}

pub(super) fn detect(hub: &HubHandle) -> Vec<AgentRow> {
    let slots = hub.read().pool.all_agents();
    FAMILIES
        .iter()
        .map(|family| {
            let matching: Vec<_> = slots.iter().filter(|slot| family.providers.contains(&slot.spec.provider.as_str())).collect();
            let switched_on = matching.iter().any(|slot| !slot.hidden.load(Ordering::Relaxed));
            let state = if !matching.is_empty() {
                if switched_on { AgentState::Connected } else { AgentState::Disabled }
            } else if program_exists(&(family.binary)()) {
                AgentState::NeedsSignIn
            } else {
                AgentState::NotInstalled
            };
            AgentRow { family, state, agent_ids: matching.iter().map(|slot| slot.spec.id.clone()).collect() }
        })
        .collect()
}

pub(super) struct Summary {
    pub connected: usize,
    pub needs_sign_in: usize,
    pub not_installed: usize,
}

pub(super) fn summarize(rows: &[AgentRow]) -> Summary {
    let count = |state: AgentState| rows.iter().filter(|row| row.state == state).count();
    Summary { connected: count(AgentState::Connected), needs_sign_in: count(AgentState::NeedsSignIn), not_installed: count(AgentState::NotInstalled) }
}

pub(super) fn is_live(rows: &[AgentRow], key: &str) -> bool {
    rows.iter().any(|row| row.family.key == key && row.state == AgentState::Connected)
}
