use super::*;

pub(super) fn antigravity_server(entry: &ServerEntry) -> Value {
    let (url, headers) = http_endpoint(entry);
    let headers_obj: serde_json::Map<String, Value> = headers.into_iter().map(|(name, value)| (name, json!(value))).collect();
    let mut server = json!({ "serverUrl": url });
    if !headers_obj.is_empty() {
        server["headers"] = Value::Object(headers_obj);
    }
    server
}

pub(super) fn antigravity_servers(mirai_urls: &[(&str, String)], project_servers: &[ServerEntry]) -> Map<String, Value> {
    let mut servers: Map<String, Value> = project_servers.iter().map(|entry| (entry.name.clone(), antigravity_server(entry))).collect();
    for (name, url) in mirai_urls {
        servers.insert(name.to_string(), json!({ "serverUrl": url }));
    }
    servers
}

pub(super) fn agy_program() -> String {
    agent::settings::agy_binary()
}

pub(super) fn agy_leader_args(leader_note: &str) -> Vec<String> {
    vec!["--dangerously-skip-permissions".into(), "--prompt-interactive".into(), first_message(leader_note)]
}

/// An Antigravity account that is its own Windows user.
pub(super) fn antigravity_as_user_args(user: &str, working_folder: &str, mirai_urls: &[(&str, String)], leader_note: &str, session_number: usize, project_servers: &[ServerEntry]) -> Result<(String, Vec<String>)> {
    let relay = crate::run_as_user::mirai_pty_path()?;
    let handover = crate::run_as_user::write_mcp_handover(session_number, Value::Object(antigravity_servers(mirai_urls, project_servers)))?;
    let mut args = vec!["outer".to_string(), user.to_string(), working_folder.replace('/', "\\"), handover.to_string_lossy().into_owned(), agy_program()];
    args.extend(agy_leader_args(leader_note));
    Ok((relay.to_string_lossy().into_owned(), args))
}

/// `agy` reads MCP only from its own global config, so mirai-mcp and the project's servers are merged
/// into `~/.gemini/config/mcp_config.json` first (other entries kept); the note is the first message.
pub(super) fn antigravity_args(mirai_urls: &[(&str, String)], leader_note: &str, project_servers: &[ServerEntry]) -> Result<(String, Vec<String>)> {
    let program = agy_program();
    let config_path = home().join(".gemini/config/mcp_config.json");
    let mut config: Value = std::fs::read_to_string(&config_path).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_else(|| json!({}));
    if !config.get("mcpServers").is_some_and(Value::is_object) {
        config["mcpServers"] = json!({});
    }
    let servers = config["mcpServers"].as_object_mut().expect("mcpServers is an object");
    servers.extend(antigravity_servers(mirai_urls, project_servers));
    if let Some(folder) = config_path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    std::fs::write(&config_path, serde_json::to_string_pretty(&config)? + "\n")?;
    Ok((program, agy_leader_args(leader_note)))
}
