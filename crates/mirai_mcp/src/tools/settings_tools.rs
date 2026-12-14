use super::*;

pub(super) fn mcp_servers_list() -> Value {
    let servers: Vec<Value> = agent::mcp_router::load()
        .iter()
        .map(|server| {
            let (kind, target) = match &server.kind {
                agent::mcp_router::ServerKind::Stdio { command, args, .. } => ("stdio", format!("{command} {}", args.join(" "))),
                agent::mcp_router::ServerKind::Http { url, .. } => ("http", url.clone()),
            };
            let worker_url = match &server.kind {
                agent::mcp_router::ServerKind::Stdio { .. } => format!("http://127.0.0.1:{}/router/{}", paths::mcp_port(), server.name),
                agent::mcp_router::ServerKind::Http { url, .. } => url.clone(),
            };
            json!({ "name": server.name, "kind": kind, "target": target, "on": !server.disabled, "blockedTools": server.blocked_tools, "workerUrl": worker_url })
        })
        .collect();
    json!({ "file": agent::mcp_router::config_path(), "servers": servers })
}

pub(super) async fn settings_get(hub: &HubHandle) -> Value {
    let (dark, default_agent) = {
        let hub = hub.read();
        let default_agent = (hub.default_agent < hub.pool.agent_count()).then(|| hub.pool.agent(hub.default_agent).spec.id.clone());
        (hub.dark_theme, default_agent)
    };
    json!({
        "dark": dark,
        "defaultAgent": default_agent,
        "globalRules": agent::brain::global_rules(),
        "miraiFolder": paths::mirai_dir(),
        "mcpServers": mcp_servers_list()["servers"],
    })
}

pub(super) async fn settings_set(hub: &HubHandle, arguments: &Value) -> Result<Value> {
    let mut changed = Vec::new();
    if let Some(dark) = arguments.get("dark").and_then(Value::as_bool) {
        hub.call(HubCall::SetTheme { dark }).await?;
        changed.push("dark");
    }
    if let Some(agent_id) = arguments.get("default_agent").and_then(Value::as_str) {
        let answer = hub.call(HubCall::SetDefaultAgent { agent_id: agent_id.to_string() }).await?;
        if answer.get("error").is_some() {
            return Ok(answer);
        }
        changed.push("default_agent");
    }
    if let Some(rules) = arguments.get("global_rules").and_then(Value::as_str) {
        std::fs::create_dir_all(paths::mirai_dir())?;
        write_rules_file(rules)?;
        changed.push("global_rules");
    }
    Ok(json!({ "changed": changed }))
}

pub(crate) fn write_rules_file(rules: &str) -> std::io::Result<()> {
    let path = paths::rules_file();
    let temporary = path.with_extension("md.tmp");
    std::fs::write(&temporary, rules)?;
    std::fs::rename(&temporary, &path)
}

pub(super) async fn api_keys_add(hub: &HubHandle, arguments: &Value) -> Result<Value> {
    let text_argument = |key: &str| arguments.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
    let service = text_argument("service").trim().to_lowercase();
    let known = agent::api_keys::SERVICES.iter().find(|known| known.id == service);
    let account_id = text_argument("account_id");
    let base_url = match (text_argument("base_url").trim(), known) {
        ("", Some(_)) if agent::api_keys::needs_account_id(&service) => {
            if account_id.trim().is_empty() {
                return Ok(json!({ "error": "Cloudflare needs the account id" }));
            }
            agent::api_keys::cloudflare_url(&account_id)
        }
        ("", Some(known)) => known.base_url.to_string(),
        ("", None) => return Ok(json!({ "error": "a new service needs base_url" })),
        (typed, _) => typed.to_string(),
    };
    let keys: Vec<String> = text_argument("keys").split(|character: char| character.is_whitespace() || character == ',').filter(|key| !key.is_empty()).map(String::from).collect();
    if keys.is_empty() {
        return Ok(json!({ "error": "no keys given" }));
    }
    let account = text_argument("account");
    let results = match tokio::task::spawn_blocking(move || agent::api_keys::add(&service, &base_url, &keys, &account)).await? {
        Ok(results) => results,
        Err(error) => return Ok(json!({ "error": error.to_string() })),
    };
    let rows: Vec<Value> = results
        .iter()
        .map(|(name, result)| match result {
            Ok(models) => json!({ "providerId": name, "models": models }),
            Err(error) => json!({ "key": name, "error": error.to_string() }),
        })
        .collect();
    let saved = results.iter().filter(|(_, result)| result.is_ok()).count();
    let restarted = if saved > 0 { hub.call(HubCall::RestartOpencode).await.unwrap_or_default()["restarted"].clone() } else { Value::Null };
    Ok(json!({ "saved": saved, "results": rows, "restarted": restarted }))
}

pub(super) async fn kaggle_switch(hub: &HubHandle, arguments: &Value) -> Result<Value> {
    let text_argument = |key: &str| arguments.get(key).and_then(Value::as_str).map(String::from);
    let pair = match (text_argument("base_url"), text_argument("api_key")) {
        (Some(base_url), Some(api_key)) => Some((base_url, api_key)),
        _ => agent::kaggle::parse_pasted(&text_argument("pasted").unwrap_or_default()),
    };
    let Some((base_url, api_key)) = pair else {
        return Ok(json!({ "error": "give base_url and api_key (or pasted text with BASE_URL=… API_KEY=…)" }));
    };
    match tokio::task::spawn_blocking(move || agent::kaggle::switch(&base_url, &api_key)).await? {
        Ok(status) => {
            let restarted = hub.call(HubCall::RestartOpencode).await.unwrap_or_default();
            let mut reply = status.to_json();
            reply["restartedAgents"] = restarted["restarted"].clone();
            Ok(reply)
        }
        Err(error) => Ok(json!({ "error": error.to_string() })),
    }
}
