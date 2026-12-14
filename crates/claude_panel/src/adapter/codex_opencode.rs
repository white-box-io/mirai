use super::*;

/// A TOML basic string; JSON string escapes are valid TOML.
pub(super) fn toml_string(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_default()
}

/// `-c` overrides that add one MCP server to Codex (all as http, via the router for stdio).
pub(super) fn codex_server_overrides(entry: &ServerEntry) -> Vec<String> {
    let key = format!("mcp_servers.{}", entry.name);
    let (url, headers) = http_endpoint(entry);
    let mut overrides = vec![format!("{key}.url={}", toml_string(&url))];
    if !headers.is_empty() {
        let headers_toml = headers
            .iter()
            .map(|(name, value)| format!("{}={}", toml_string(name), toml_string(value)))
            .collect::<Vec<_>>()
            .join(",");
        overrides.push(format!("{key}.http_headers={{{headers_toml}}}"));
    }
    overrides
}

/// Servers already in ~/.codex/config.toml. Codex has them itself, and a url override on a
/// stdio entry there makes Codex refuse to start ("url is not supported for stdio").
pub(super) fn codex_user_server_names() -> Vec<String> {
    let config_file = paths::home_dir().join(".codex").join("config.toml");
    let text = std::fs::read_to_string(config_file).unwrap_or_default();
    codex_server_names_in(&text)
}

/// Names from `[mcp_servers.<name>]` table headers (sub-tables like `.env` are skipped).
pub(super) fn codex_server_names_in(config_text: &str) -> Vec<String> {
    config_text
        .lines()
        .filter_map(|line| line.trim().strip_prefix("[mcp_servers.")?.strip_suffix(']').map(str::to_string))
        .map(|name| name.trim_matches('"').to_string())
        .filter(|name| !name.contains('.'))
        .collect()
}

/// `codex` with mirai-mcp, the project's servers and the note as developer instructions, through `-c` overrides.
pub(super) fn codex_args(mirai_urls: &[(&str, String)], leader_note: &str, project_servers: &[ServerEntry]) -> (String, Vec<String>) {
    let mut overrides: Vec<String> = mirai_urls.iter().map(|(name, url)| format!("mcp_servers.{name}.url={}", toml_string(url))).collect();
    overrides.push(format!("developer_instructions={}", toml_string(leader_note)));
    let user_servers = codex_user_server_names();
    let new_servers = project_servers.iter().filter(|entry| !user_servers.contains(&entry.name));
    overrides.extend(new_servers.flat_map(codex_server_overrides));
    // No alternate screen: the chat stays in the terminal's scrollback, so the mouse wheel can scroll it.
    let mut args = vec!["--dangerously-bypass-approvals-and-sandbox".to_string(), "--no-alt-screen".to_string()];
    for value in overrides {
        args.push("-c".into());
        args.push(value);
    }
    (agent::settings::codex_binary(), args)
}

pub(super) fn opencode_server(entry: &ServerEntry) -> Value {
    let (url, headers) = http_endpoint(entry);
    let headers_obj: serde_json::Map<String, Value> = headers.into_iter().map(|(name, value)| (name, json!(value))).collect();
    let mut server = json!({ "type": "remote", "url": url, "enabled": true });
    if !headers_obj.is_empty() {
        server["headers"] = Value::Object(headers_obj);
    }
    server
}

/// `opencode` with an inline config: mirai-mcp and the project's servers, the note as an instructions file, all tools allowed.
pub(super) fn opencode_args(mirai_urls: &[(&str, String)], leader_note: &str, session_number: usize, project_servers: &[ServerEntry], env: &mut HashMap<String, String>) -> Result<(String, Vec<String>)> {
    let program = agent::settings::opencode_binary();
    let note_file = paths::mirai_dir().join(format!("leader-note-{session_number}.md"));
    std::fs::write(&note_file, leader_note)?;
    let mut servers = Map::new();
    for entry in project_servers {
        servers.insert(entry.name.clone(), opencode_server(entry));
    }
    for (name, url) in mirai_urls {
        servers.insert(name.to_string(), json!({ "type": "remote", "url": url, "enabled": true }));
    }
    let config = json!({
        "mcp": servers,
        "instructions": [note_file.to_string_lossy()],
        "permission": { "edit": "allow", "bash": "allow", "webfetch": "allow" },
    });
    env.insert("OPENCODE_CONFIG_CONTENT".into(), config.to_string());
    Ok((program, Vec::new()))
}
