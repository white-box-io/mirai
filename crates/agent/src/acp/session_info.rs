use super::*;

pub(super) fn acp_session_info(reply: &Value) -> SessionInfo {
    let models = reply
        .pointer("/models/availableModels")
        .and_then(Value::as_array)
        .map(|models| {
            models
                .iter()
                .filter_map(|model| {
                    let id = model.get("modelId")?.as_str()?.to_string();
                    let name = model.get("name").and_then(Value::as_str).unwrap_or(&id).to_string();
                    Some((id, name))
                })
                .collect()
        })
        .unwrap_or_default();
    let model_notes = reply
        .pointer("/models/availableModels")
        .and_then(Value::as_array)
        .map(|models| {
            models
                .iter()
                .filter_map(|model| Some((model.get("modelId")?.as_str()?.to_string(), model.get("description")?.as_str()?.to_string())))
                .collect()
        })
        .unwrap_or_default();
    let mut info = SessionInfo {
        session_id: reply.get("sessionId").and_then(Value::as_str).unwrap_or_default().to_string(),
        current_model: reply.pointer("/models/currentModelId").and_then(Value::as_str).map(String::from),
        models,
        model_notes,
        ..SessionInfo::default()
    };
    let config_options_raw = reply.get("configOptions").and_then(Value::as_array).cloned().unwrap_or_default();
    let option_in = |category: &str| config_options_raw.iter().find(|option| option.get("category").and_then(Value::as_str) == Some(category));
    if let Some(option) = option_in("model") {
        info.model_config_id = option.get("id").and_then(Value::as_str).map(String::from);
        if info.models.is_empty() {
            info.models = select_values(option);
            info.model_notes = select_notes(option);
            info.current_model = option.get("currentValue").and_then(Value::as_str).map(String::from);
        } else if info.current_model.is_none() {
            info.current_model = option.get("currentValue").and_then(Value::as_str).map(String::from);
        }
    }
    if let Some(option) = option_in("thought_level") {
        info.efforts = select_values(option).into_iter().map(|(value, _)| value).collect();
        info.effort_config_id = option.get("id").and_then(Value::as_str).map(String::from);
        info.current_effort = option.get("currentValue").and_then(Value::as_str).map(String::from);
    }
    // Parse mode from config options or from modes field.
    if let Some(option) = option_in("mode") {
        info.modes = select_values(option)
            .into_iter()
            .map(|(id, name)| SessionMode {
                id,
                name: name.clone(),
                description: String::new(),
            })
            .collect();
        info.mode_config_id = option.get("id").and_then(Value::as_str).map(String::from);
        info.current_mode = option.get("currentValue").and_then(Value::as_str).map(String::from);
    }
    if let Some(modes_value) = reply.get("modes").or_else(|| reply.get("availableModes")) {
        if let Some(available) = modes_value.get("availableModes").and_then(Value::as_array) {
            info.modes = available
                .iter()
                .filter_map(|mode| {
                    let id = mode.get("id")?.as_str()?.to_string();
                    let name = mode.get("name").and_then(Value::as_str).unwrap_or(&id).to_string();
                    let description = mode
                        .get("description")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string();
                    Some(SessionMode { id, name, description })
                })
                .collect();
        }
        if info.current_mode.is_none() {
            info.current_mode = modes_value
                .get("currentModeId")
                .and_then(Value::as_str)
                .map(String::from);
        }
    }
    // Store all parsed config options.
    info.config_options = parse_config_options(&json!(config_options_raw));
    // Parse commands from the reply if present.
    if let Some(commands) = reply.get("availableCommands") {
        info.commands = parse_commands(&json!({ "availableCommands": commands }));
    }
    info
}

/// (value, name) pairs of a `select` config option (flat or grouped).
/// (value, description) of each choice that has a description, groups included.
pub(super) fn select_notes(option: &Value) -> Vec<(String, String)> {
    let entries = option.get("options").and_then(Value::as_array).cloned().unwrap_or_default();
    let flat = entries.iter().flat_map(|entry| entry.get("options").and_then(Value::as_array).cloned().unwrap_or_else(|| vec![entry.clone()]));
    flat.filter_map(|entry| Some((entry.get("value")?.as_str()?.to_string(), entry.get("description")?.as_str()?.to_string()))).collect()
}

pub(super) fn select_values(option: &Value) -> Vec<(String, String)> {
    let mut values = Vec::new();
    for entry in option.get("options").and_then(Value::as_array).cloned().unwrap_or_default() {
        if let Some(group) = entry.get("options").and_then(Value::as_array) {
            for grouped in group {
                push_select_value(&mut values, grouped);
            }
        } else {
            push_select_value(&mut values, &entry);
        }
    }
    values
}

pub(super) fn push_select_value(values: &mut Vec<(String, String)>, entry: &Value) {
    if let Some(value) = entry.get("value").and_then(Value::as_str) {
        let name = entry.get("name").and_then(Value::as_str).unwrap_or(value);
        values.push((value.to_string(), name.to_string()));
    }
}

pub(super) async fn write_line(stdin: &Mutex<AgentInput>, message: &Value) -> Result<()> {
    let mut line = serde_json::to_vec(message)?;
    line.push(b'\n');
    let mut stdin = stdin.lock().await;
    stdin.write_all(&line).await?;
    stdin.flush().await?;
    Ok(())
}
