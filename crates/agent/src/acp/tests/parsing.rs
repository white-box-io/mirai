use super::*;

#[test]
pub(super) fn parse_commands_basic() {
    let update = json!({
        "availableCommands": [
            { "name": "compact", "description": "Compact conversation history" },
            { "name": "model", "description": "Switch model", "input": { "hint": "model name" } },
            { "name": "review", "description": "Review changes" }
        ]
    });
    let commands = parse_commands(&update);
    assert_eq!(commands.len(), 3);
    assert_eq!(commands[0].name, "compact");
    assert_eq!(commands[0].description, "Compact conversation history");
    assert!(commands[0].input_hint.is_none());
    assert_eq!(commands[1].name, "model");
    assert_eq!(commands[1].input_hint.as_deref(), Some("model name"));
    assert_eq!(commands[2].name, "review");
}

#[test]
pub(super) fn parse_commands_empty() {
    let update = json!({});
    let commands = parse_commands(&update);
    assert!(commands.is_empty());
}

#[test]
pub(super) fn parse_commands_missing_name() {
    let update = json!({
        "availableCommands": [
            { "description": "no name field" },
            { "name": "valid", "description": "has name" }
        ]
    });
    let commands = parse_commands(&update);
    assert_eq!(commands.len(), 1);
    assert_eq!(commands[0].name, "valid");
}

// ── 2. Session modes and config options ─────────────────────────────

#[test]
pub(super) fn acp_session_info_modes_from_reply() {
    let reply = json!({
        "sessionId": "sess-1",
        "modes": {
            "availableModes": [
                { "id": "default", "name": "Default", "description": "Normal operation" },
                { "id": "plan", "name": "Plan", "description": "Plan mode" },
                { "id": "bypassPermissions", "name": "Bypass Permissions", "description": "Skip permission prompts" }
            ],
            "currentModeId": "default"
        }
    });
    let info = acp_session_info(&reply);
    assert_eq!(info.session_id, "sess-1");
    assert_eq!(info.modes.len(), 3);
    assert_eq!(info.modes[0].id, "default");
    assert_eq!(info.modes[0].name, "Default");
    assert_eq!(info.modes[1].id, "plan");
    assert_eq!(info.current_mode.as_deref(), Some("default"));
}

#[test]
pub(super) fn acp_session_info_config_options_model() {
    // OpenCode-style: models come from a config option, not from models field.
    let reply = json!({
        "sessionId": "sess-2",
        "configOptions": [
            {
                "id": "model-selector",
                "name": "Model",
                "category": "model",
                "currentValue": "claude-sonnet-4-20250514",
                "options": [
                    { "value": "claude-sonnet-4-20250514", "name": "Claude Sonnet 4" },
                    { "value": "claude-opus-4-20250514", "name": "Claude Opus 4" }
                ]
            },
            {
                "id": "thought-level",
                "name": "Thinking",
                "category": "thought_level",
                "currentValue": "medium",
                "options": [
                    { "value": "low", "name": "Low" },
                    { "value": "medium", "name": "Medium" },
                    { "value": "high", "name": "High" }
                ]
            },
            {
                "id": "mode-selector",
                "name": "Mode",
                "category": "mode",
                "currentValue": "default",
                "options": [
                    { "value": "default", "name": "Default" },
                    { "value": "plan", "name": "Plan" }
                ]
            }
        ]
    });
    let info = acp_session_info(&reply);
    assert_eq!(info.session_id, "sess-2");
    // Models from config option.
    assert_eq!(info.models.len(), 2);
    assert_eq!(info.models[0].0, "claude-sonnet-4-20250514");
    assert_eq!(info.models[0].1, "Claude Sonnet 4");
    assert_eq!(info.model_config_id.as_deref(), Some("model-selector"));
    assert_eq!(info.current_model.as_deref(), Some("claude-sonnet-4-20250514"));
    // Effort / thinking levels.
    assert_eq!(info.efforts, vec!["low", "medium", "high"]);
    assert_eq!(info.effort_config_id.as_deref(), Some("thought-level"));
    assert_eq!(info.current_effort.as_deref(), Some("medium"));
    // Modes from config option.
    assert_eq!(info.modes.len(), 2);
    assert_eq!(info.modes[0].id, "default");
    assert_eq!(info.mode_config_id.as_deref(), Some("mode-selector"));
    assert_eq!(info.current_mode.as_deref(), Some("default"));
    // All config options stored.
    assert_eq!(info.config_options.len(), 3);
}

#[test]
pub(super) fn acp_session_info_models_from_models_field() {
    let reply = json!({
        "sessionId": "sess-3",
        "models": {
            "availableModels": [
                { "modelId": "gpt-4o", "name": "GPT-4o" },
                { "modelId": "claude-sonnet-4-20250514", "name": "Claude Sonnet 4" }
            ],
            "currentModelId": "gpt-4o"
        }
    });
    let info = acp_session_info(&reply);
    assert_eq!(info.models.len(), 2);
    assert_eq!(info.models[0].0, "gpt-4o");
    assert_eq!(info.current_model.as_deref(), Some("gpt-4o"));
    assert!(info.model_config_id.is_none());
}

#[test]
pub(super) fn acp_session_info_keeps_model_config_id_when_models_present() {
    let reply = json!({
        "sessionId": "sess-4",
        "models": {
            "availableModels": [
                { "modelId": "opencode/deepseek-v4.1-flash-free", "name": "DeepSeek" },
                { "modelId": "cloudflare-2/@cf/openai/gpt-oss-120b", "name": "GPT-OSS 120B" }
            ],
            "currentModelId": "opencode/deepseek-v4.1-flash-free"
        },
        "configOptions": [
            {
                "id": "model",
                "category": "model",
                "type": "select",
                "currentValue": "opencode/deepseek-v4.1-flash-free",
                "options": [
                    { "value": "opencode/deepseek-v4.1-flash-free", "name": "DeepSeek" },
                    { "value": "cloudflare-2/@cf/openai/gpt-oss-120b", "name": "GPT-OSS 120B" }
                ]
            }
        ]
    });
    let info = acp_session_info(&reply);
    assert_eq!(info.models.len(), 2);
    assert_eq!(info.current_model.as_deref(), Some("opencode/deepseek-v4.1-flash-free"));
    assert_eq!(info.model_config_id.as_deref(), Some("model"));
}

#[test]
pub(super) fn parse_config_options_basic() {
    let options = json!([
        {
            "id": "fast-mode",
            "name": "Fast Mode",
            "category": "fast",
            "currentValue": "off",
            "options": [
                { "value": "on", "name": "On" },
                { "value": "off", "name": "Off" }
            ]
        }
    ]);
    let parsed = parse_config_options(&options);
    assert_eq!(parsed.len(), 1);
    assert_eq!(parsed[0].id, "fast-mode");
    assert_eq!(parsed[0].category.as_deref(), Some("fast"));
    assert_eq!(parsed[0].current_value.as_deref(), Some("off"));
    assert_eq!(parsed[0].values.len(), 2);
}

#[test]
pub(super) fn parse_config_options_grouped() {
    // Options grouped (like model families).
    let options = json!([
        {
            "id": "model-grouped",
            "name": "Model",
            "category": "model",
            "options": [
                {
                    "group": "Anthropic",
                    "options": [
                        { "value": "claude-sonnet-4-20250514", "name": "Sonnet 4" },
                        { "value": "claude-opus-4-20250514", "name": "Opus 4" }
                    ]
                },
                {
                    "group": "OpenAI",
                    "options": [
                        { "value": "gpt-4o", "name": "GPT-4o" }
                    ]
                }
            ]
        }
    ]);
    let parsed = parse_config_options(&options);
    assert_eq!(parsed.len(), 1);
    assert_eq!(parsed[0].values.len(), 3);
    assert_eq!(parsed[0].values[0].0, "claude-sonnet-4-20250514");
    assert_eq!(parsed[0].values[2].0, "gpt-4o");
}

// ── 3. Permission requests ──────────────────────────────────────────

#[test]
pub(super) fn parse_permission_request_basic() {
    // The adapter's shape: the title sits on the tool call (claude-agent-acp v1/acp-agent.ts).
    let params = json!({
        "sessionId": "sess-1",
        "toolCall": { "toolCallId": "toolu_1", "title": "Run bash command: rm -rf /tmp/test" },
        "description": "The agent wants to execute a shell command.",
        "options": [
            { "optionId": "allow-once", "kind": "allow_once", "name": "Allow once" },
            { "optionId": "allow-always", "kind": "allow_always", "name": "Always allow" },
            { "optionId": "deny", "kind": "deny", "name": "Deny" }
        ]
    });
    let request = parse_permission_request(&params, 7);
    assert_eq!(request.request_id, 7);
    assert_eq!(request.tool_call_id.as_deref(), Some("toolu_1"));
    assert_eq!(request.title, "Run bash command: rm -rf /tmp/test");
    assert_eq!(request.description.as_deref(), Some("The agent wants to execute a shell command."));
    assert_eq!(request.options.len(), 3);
    assert_eq!(request.options[0].option_id, "allow-once");
    assert_eq!(request.options[0].kind.as_deref(), Some("allow_once"));
    assert_eq!(request.options[0].name.as_deref(), Some("Allow once"));
    assert_eq!(request.options[1].option_id, "allow-always");
    assert_eq!(request.options[2].option_id, "deny");
}

#[test]
pub(super) fn parse_permission_request_minimal() {
    let params = json!({
        "title": "Write file: /tmp/test.txt",
        "options": [
            { "optionId": "allow" }
        ]
    });
    let request = parse_permission_request(&params, 1);
    assert_eq!(request.title, "Write file: /tmp/test.txt");
    assert!(request.description.is_none());
    assert_eq!(request.options.len(), 1);
    assert_eq!(request.options[0].option_id, "allow");
    assert!(request.options[0].kind.is_none());
    assert!(request.options[0].name.is_none());
}
