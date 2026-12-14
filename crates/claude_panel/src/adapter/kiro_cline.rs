use super::*;

pub(super) fn kiro_server(entry: &ServerEntry) -> Value {
    let (url, headers) = http_endpoint(entry);
    let headers_obj: serde_json::Map<String, Value> = headers.into_iter().map(|(name, value)| (name, json!(value))).collect();
    let mut server = json!({ "type": "http", "url": url });
    if !headers_obj.is_empty() {
        server["headers"] = Value::Object(headers_obj);
    }
    server
}

/// `kiro-cli chat` with a Mirai agent profile that carries mirai-mcp, the project's servers and the note as its prompt.
pub(super) fn kiro_args(mirai_urls: &[(&str, String)], leader_note: &str, session_number: usize, project_servers: &[ServerEntry], env: &HashMap<String, String>) -> Result<(String, Vec<String>)> {
    let program = agent::settings::kiro_binary();
    let agent_name = format!("mirai-leader-{session_number}");
    let kiro_home = env.get("KIRO_HOME").map(PathBuf::from).unwrap_or_else(|| home().join(".kiro"));
    let agents_dir = kiro_home.join("agents");
    std::fs::create_dir_all(&agents_dir)?;
    let mut servers = Map::new();
    for entry in project_servers {
        servers.insert(entry.name.clone(), kiro_server(entry));
    }
    for (name, url) in mirai_urls {
        servers.insert(name.to_string(), json!({ "type": "http", "url": url }));
    }
    let agent = json!({
        "name": agent_name,
        "description": "Mirai leader session",
        "prompt": leader_note,
        "mcpServers": servers,
        "tools": ["*"],
        "allowedTools": ["*"],
        "useLegacyMcpJson": true,
    });
    std::fs::write(agents_dir.join(format!("{agent_name}.json")), serde_json::to_string_pretty(&agent)?)?;
    let args = vec!["chat".into(), "--trust-all-tools".into(), "--agent".into(), agent_name];
    Ok((program, args))
}

/// Cline 3 rejects "http" (its whole MCP file fails to load); it takes "streamableHttp" or "sse".
pub(super) const CLINE_HTTP_TYPE: &str = "streamableHttp";

pub(super) fn cline_server(entry: &ServerEntry) -> Value {
    let (url, headers) = http_endpoint(entry);
    let headers_obj: serde_json::Map<String, Value> = headers.into_iter().map(|(name, value)| (name, json!(value))).collect();
    let mut server = json!({ "type": CLINE_HTTP_TYPE, "url": url });
    if !headers_obj.is_empty() {
        server["headers"] = Value::Object(headers_obj);
    }
    server
}

/// The interactive Cline argv after its script. `--auto-approve` takes a value, so it is always written as one token.
pub(super) fn cline_flags(options: Option<&ClineOptions>) -> Vec<String> {
    let options = options.cloned().unwrap_or_default();
    let auto_approve = options.auto_approve != "ask";
    let mut args = vec!["--tui".to_string(), format!("--auto-approve={auto_approve}")];
    args.extend(options.startup_flags());
    args
}

/// `node <cline script>` in its TUI. Cline keeps its own config folder (where its login lives); only its MCP
/// list is swapped for this session's file through `CLINE_MCP_SETTINGS_PATH`.
pub(super) fn cline_args(mirai_urls: &[(&str, String)], session_number: usize, project_servers: &[ServerEntry], options: Option<&ClineOptions>, env: &mut HashMap<String, String>) -> Result<(String, Vec<String>)> {
    let script = agent::settings::cline_script(None).ok_or_else(|| anyhow::anyhow!("{}", agent::settings::CLINE_NOT_FOUND))?;
    let mut mcp_servers = Map::new();
    for (name, url) in mirai_urls {
        mcp_servers.insert(name.to_string(), json!({ "type": CLINE_HTTP_TYPE, "url": url }));
    }
    for entry in project_servers {
        mcp_servers.insert(entry.name.clone(), cline_server(entry));
    }
    let settings_file = paths::mirai_dir().join(format!("cline-leader-{session_number}-mcp.json"));
    std::fs::write(&settings_file, serde_json::to_string_pretty(&json!({ "mcpServers": mcp_servers }))?)?;
    env.insert("CLINE_MCP_SETTINGS_PATH".into(), settings_file.to_string_lossy().into_owned());
    let mut args = vec![script];
    args.extend(cline_flags(options));
    Ok((agent::settings::node_binary(), args))
}
