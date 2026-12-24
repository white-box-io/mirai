use super::*;

/// A permission request forwarded to the UI.
#[derive(Debug, Clone)]
pub struct PermissionRequest {
    /// JSON-RPC id of the request; pass it back to `answer_permission`.
    pub request_id: u64,
    /// The tool call this asks about, so the UI can show the prompt on its row.
    pub tool_call_id: Option<String>,
    /// The tool's ACP kind (read, edit, delete, move, search, execute, think, fetch, other) when the agent says it.
    pub tool_kind: Option<String>,
    pub title: String,
    pub description: Option<String>,
    pub options: Vec<PermissionOption>,
    /// The command it wants to run, when it is one.
    pub command: Option<String>,
    /// What "Always allow …" would add; None when nothing safe can be offered.
    pub always_rule: Option<String>,
    /// The files it wants to change.
    pub paths: Vec<String>,
}

/// One option the user can pick in a permission prompt.
#[derive(Debug, Clone)]
pub struct PermissionOption {
    pub option_id: String,
    pub kind: Option<String>,
    pub name: Option<String>,
}

/// The user's answer to a permission request.
#[derive(Debug, Clone)]
pub enum PermissionAnswer {
    /// The user picked an option by its id.
    Selected(String),
    /// The user dismissed / cancelled the prompt.
    Cancelled,
}

/// Parse the permission request params the adapter sends.
pub(super) fn parse_permission_request(params: &Value, request_id: u64) -> PermissionRequest {
    let title = params
        .pointer("/toolCall/title")
        .or_else(|| params.get("title"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let tool_call_id = params.pointer("/toolCall/toolCallId").and_then(Value::as_str).map(String::from);
    let tool_kind = params.pointer("/toolCall/kind").and_then(Value::as_str).map(String::from);
    let description = params
        .get("description")
        .and_then(Value::as_str)
        .map(String::from);
    let options = params
        .get("options")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
        .iter()
        .filter_map(|opt| {
            let option_id = opt.get("optionId")?.as_str()?.to_string();
            let kind = opt.get("kind").and_then(Value::as_str).map(String::from);
            let name = opt.get("name").and_then(Value::as_str).map(String::from);
            Some(PermissionOption {
                option_id,
                kind,
                name,
            })
        })
        .collect();
    PermissionRequest {
        request_id,
        tool_call_id,
        tool_kind,
        title,
        description,
        options,
        command: None,
        always_rule: None,
        paths: Vec::new(),
    }
}

fn option_of_kind(options: &[PermissionOption], kind: &str) -> Option<String> {
    options.iter().find(|option| option.kind.as_deref() == Some(kind)).map(|option| option.option_id.clone())
}

pub fn allow_option_id(options: &[PermissionOption], prefer_always: bool) -> Option<String> {
    let (first, second) = if prefer_always { ("allow_always", "allow_once") } else { ("allow_once", "allow_always") };
    option_of_kind(options, first).or_else(|| option_of_kind(options, second))
}

pub fn reject_option_id(options: &[PermissionOption]) -> Option<String> {
    option_of_kind(options, "reject_once").or_else(|| option_of_kind(options, "reject_always"))
}

/// One stored session from `session/list`.
#[derive(Debug, Clone)]
pub struct StoredSession {
    pub session_id: String,
    pub title: String,
    pub updated_at: String,
    pub cwd: String,
}

pub(super) fn parse_stored_sessions(reply: &Value) -> Vec<StoredSession> {
    let text = |session: &Value, key: &str| session.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
    reply
        .get("sessions")
        .and_then(Value::as_array)
        .map(|sessions| {
            sessions
                .iter()
                .filter_map(|session| {
                    Some(StoredSession {
                        session_id: session.get("sessionId")?.as_str()?.to_string(),
                        title: text(session, "title"),
                        updated_at: text(session, "updatedAt"),
                        cwd: text(session, "cwd"),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// What a new session offers.
#[derive(Debug, Clone, Default)]
pub struct SessionInfo {
    pub session_id: String,
    pub current_model: Option<String>,
    pub models: Vec<(String, String)>,
    /// (model id, one-line description) when the agent gives one.
    pub model_notes: Vec<(String, String)>,
    /// Set when models come from a config option (OpenCode) instead of `session/set_model`.
    pub model_config_id: Option<String>,
    /// Thinking / reasoning levels the agent offers.
    pub efforts: Vec<String>,
    pub current_effort: Option<String>,
    pub effort_config_id: Option<String>,
    /// Session modes (default, acceptEdits, plan, auto, bypassPermissions).
    pub modes: Vec<SessionMode>,
    pub current_mode: Option<String>,
    pub mode_config_id: Option<String>,
    /// All config options the session advertises.
    pub config_options: Vec<ConfigOption>,
    /// Slash commands the session offers.
    pub commands: Vec<SlashCommand>,
    /// Whether the agent declares resume capability.
    pub supports_resume: bool,
    /// Set when `session/load` failed and a new session was opened instead; says why.
    pub resume_fallback: Option<String>,
}
