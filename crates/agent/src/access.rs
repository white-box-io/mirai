//! What an agent may do without asking you: one set of levels for every agent.

use serde::{Deserialize, Serialize};

mod command;
pub use command::command_is_allowed;
mod paths;
mod registry;
pub use registry::{forget_session_access, session_access, set_session_access};
mod rules;
pub use rules::suggested_rule;
#[cfg(test)]
mod tests;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccessLevel {
    ReadOnly,
    #[default]
    Ask,
    Edit,
    Full,
}

impl AccessLevel {
    pub fn label(self) -> &'static str {
        match self {
            Self::ReadOnly => "Read only",
            Self::Ask => "Ask before edits",
            Self::Edit => "Edit on its own",
            Self::Full => "Full access",
        }
    }

    pub fn note(self) -> &'static str {
        match self {
            Self::ReadOnly => "Looks and answers, changes nothing",
            Self::Ask => "Asks for each edit and command",
            Self::Edit => "Edits the project, asks for commands",
            Self::Full => "Never asks",
        }
    }
}

/// The access of one live agent session.
#[derive(Debug, Clone, PartialEq)]
pub struct SessionAccess {
    pub level: AccessLevel,
    pub allowed_commands: Vec<String>,
    pub project_root: String,
    /// Plan first is researching: edits and commands always reach the hub, which refuses them.
    pub hold_changes: bool,
}

/// A session nobody set up (workers, probes) is never asked about anything.
impl Default for SessionAccess {
    fn default() -> Self {
        Self { level: AccessLevel::Full, allowed_commands: Vec::new(), project_root: String::new(), hold_changes: false }
    }
}

impl SessionAccess {
    /// Codex asks Mirai about tool calls only with "untrusted"; Mirai is then the judge.
    pub fn codex_approval_policy(&self) -> &'static str {
        if self.level == AccessLevel::Full && !self.hold_changes { "never" } else { "untrusted" }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestKind {
    Read,
    Edit,
    Command,
    Other,
}

impl RequestKind {
    /// From an ACP tool kind.
    pub fn from_tool_kind(tool_kind: &str) -> Self {
        match tool_kind {
            "read" | "search" | "think" | "fetch" => Self::Read,
            "edit" | "delete" | "move" | "write" => Self::Edit,
            "execute" => Self::Command,
            _ => Self::Other,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AccessRequest {
    pub kind: RequestKind,
    pub command: Option<String>,
    pub paths: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Allow,
    Deny,
    AskUser,
}

pub fn judge(access: &SessionAccess, request: &AccessRequest) -> Verdict {
    let verdict = judge_level(access, request);
    let held = access.hold_changes && matches!(request.kind, RequestKind::Edit | RequestKind::Command);
    if held && verdict == Verdict::Allow { Verdict::AskUser } else { verdict }
}

fn judge_level(access: &SessionAccess, request: &AccessRequest) -> Verdict {
    if access.level == AccessLevel::Full || request.kind == RequestKind::Read {
        return Verdict::Allow;
    }
    let command = request.command.as_deref().filter(|_| request.kind == RequestKind::Command);
    if access.level == AccessLevel::ReadOnly {
        let reads_only = command.is_some_and(|command| command::reads_only_or_allowed(command, &access.allowed_commands));
        return if reads_only { Verdict::Allow } else { Verdict::Deny };
    }
    let allowed_command = command.is_some_and(|command| command_is_allowed(command, &access.allowed_commands));
    let allowed_edit = access.level == AccessLevel::Edit
        && request.kind == RequestKind::Edit
        && !request.paths.is_empty()
        && request.paths.iter().all(|path| paths::is_inside(path, &access.project_root));
    if allowed_command || allowed_edit { Verdict::Allow } else { Verdict::AskUser }
}

/// ACP modes in which the agent stops asking.
const MODES_THAT_DO_NOT_ASK: &[&str] = &["acceptEdits", "bypassPermissions", "dontAsk", "auto", "autoEdit", "auto_edit", "yolo"];

/// The mode to switch a session to so that it asks Mirai again; None when it may stay.
pub fn asking_mode<'a>(level: AccessLevel, current_mode: Option<&str>, mut offered: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    let stopped_asking = level != AccessLevel::Full && current_mode.is_some_and(|mode| MODES_THAT_DO_NOT_ASK.contains(&mode));
    if stopped_asking { offered.find(|mode| *mode == "default") } else { None }
}
