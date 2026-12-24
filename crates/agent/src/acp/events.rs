use super::*;

/// Something the agent told us without being asked.
#[derive(Debug, Clone)]
pub enum AgentEvent {
    /// ACP-shaped `session/update`: message chunk, tool call, usage.
    SessionUpdate { session_id: String, update: Value },
    /// The agent wrote to stderr.
    Log(String),
    /// The account's quota changed (Codex `account/rateLimits/updated`).
    Quota(crate::quota::Quota),
    /// The agent asks permission for a tool call that its access level leaves to you.
    PermissionRequest {
        session_id: String,
        request: PermissionRequest,
    },
    /// Token usage changed.
    UsageUpdate {
        session_id: String,
        usage: UsageState,
    },
    /// Plan (todo list) changed.
    PlanUpdate {
        session_id: String,
        entries: Vec<PlanEntry>,
    },
    /// The slash-command list changed.
    CommandsUpdate {
        session_id: String,
        commands: Vec<SlashCommand>,
    },
    /// The process ended.
    Exited,
}

// ── Slash commands ──────────────────────────────────────────────────────

/// One slash command the agent offers.
#[derive(Debug, Clone)]
pub struct SlashCommand {
    pub name: String,
    pub description: String,
    pub input_hint: Option<String>,
}

/// Parse an `available_commands_update` payload into typed commands.
pub fn parse_commands(update: &Value) -> Vec<SlashCommand> {
    let commands = update
        .get("availableCommands")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    commands
        .iter()
        .filter_map(|command| {
            let name = command.get("name")?.as_str()?.to_string();
            let description = command
                .get("description")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            let input_hint = command
                .pointer("/input/hint")
                .and_then(Value::as_str)
                .map(String::from);
            Some(SlashCommand {
                name,
                description,
                input_hint,
            })
        })
        .collect()
}

// ── Session modes ───────────────────────────────────────────────────────

/// A permission/session mode the agent offers.
#[derive(Debug, Clone)]
pub struct SessionMode {
    pub id: String,
    pub name: String,
    pub description: String,
}

// ── Config options ──────────────────────────────────────────────────────

/// A parsed config option from the session.
#[derive(Debug, Clone)]
pub struct ConfigOption {
    pub id: String,
    pub name: String,
    pub category: Option<String>,
    pub current_value: Option<String>,
    pub values: Vec<(String, String)>,
}

/// Parse a single config option from JSON.
pub(super) fn parse_config_option(option: &Value) -> Option<ConfigOption> {
    let id = option.get("id")?.as_str()?.to_string();
    let name = option
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let category = option.get("category").and_then(Value::as_str).map(String::from);
    let current_value = option
        .get("currentValue")
        .and_then(Value::as_str)
        .map(String::from);
    let values = select_values(option);
    Some(ConfigOption {
        id,
        name,
        category,
        current_value,
        values,
    })
}

/// Parse all config options from a JSON array.
pub fn parse_config_options(options: &Value) -> Vec<ConfigOption> {
    options
        .as_array()
        .map(|arr| arr.iter().filter_map(parse_config_option).collect())
        .unwrap_or_default()
}

// ── Usage / plan state ──────────────────────────────────────────────────

/// Token usage snapshot from `usage_update`.
#[derive(Debug, Clone, Default)]
pub struct UsageState {
    pub used: Option<u64>,
    pub total: Option<u64>,
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub cache_read_tokens: Option<u64>,
    pub cache_creation_tokens: Option<u64>,
}

/// Parse a `usage_update` notification body.
pub fn parse_usage_update(update: &Value) -> UsageState {
    let u64_field = |key: &str| update.get(key).and_then(Value::as_u64);
    UsageState {
        used: u64_field("used"),
        total: u64_field("size").or_else(|| u64_field("contextWindow")),
        input_tokens: u64_field("input_tokens"),
        output_tokens: u64_field("output_tokens"),
        cache_read_tokens: u64_field("cache_read_input_tokens"),
        cache_creation_tokens: u64_field("cache_creation_input_tokens"),
    }
}

/// One entry in a plan / todo list.
#[derive(Debug, Clone)]
pub struct PlanEntry {
    pub content: String,
    pub status: String,
}

/// Parse a `plan` update (entries array).
pub fn parse_plan_entries(update: &Value) -> Vec<PlanEntry> {
    update
        .get("entries")
        .and_then(Value::as_array)
        .map(|entries| {
            entries
                .iter()
                .filter_map(|entry| {
                    let content = entry
                        .get("content")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string();
                    let status = entry
                        .get("status")
                        .and_then(Value::as_str)
                        .unwrap_or("pending")
                        .to_string();
                    Some(PlanEntry { content, status })
                })
                .collect()
        })
        .unwrap_or_default()
}

// ── Permission policy ───────────────────────────────────────────────────
