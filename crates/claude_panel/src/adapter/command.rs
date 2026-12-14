use super::*;

/// The terminal command for one leader session. `scope_folder` ties its mirai-mcp url to one project.
pub fn leader_cli_command(launch: &LeaderLaunch) -> Result<terminal::TerminalCommand> {
    std::fs::create_dir_all(paths::mirai_dir())?;
    let mirai_urls = paths::mirai_servers::leader_urls_for(launch.scope_folder);
    let leader_note = launch.leader_note.trim();
    let number = launch.session_number;
    let mut env: HashMap<String, String> = std::env::vars().collect();
    env.insert("TERM".into(), "xterm-256color".into());
    env.insert("COLORTERM".into(), "truecolor".into());
    let windows_user = launch.account.and_then(|account| account.windows_user.clone());
    if windows_user.is_none() {
        for (name, value) in launch.account.map(|account| account.environment.as_slice()).unwrap_or_default() {
            env.insert(name.clone(), value.clone());
        }
    }
    let project_folder = launch.scope_folder.unwrap_or(launch.working_folder);
    let project_servers = agent::project_mcp::servers_for(project_folder);
    let (program, mut args) = match launch.cli {
        LeaderCli::Claude => claude_args(&mirai_urls, leader_note, number, &project_servers)?,
        LeaderCli::Codex => {
            let defined_by_project = agent::mcp_router::codex_project_server_names(launch.working_folder);
            let servers: Vec<ServerEntry> = project_servers.iter().filter(|entry| !defined_by_project.contains(&entry.name)).cloned().collect();
            codex_args(&mirai_urls, leader_note, &servers)
        }
        LeaderCli::OpenCode => opencode_args(&mirai_urls, leader_note, number, &project_servers, &mut env)?,
        LeaderCli::Kiro => kiro_args(&mirai_urls, leader_note, number, &project_servers, &env)?,
        LeaderCli::Antigravity => match &windows_user {
            Some(user) => antigravity_as_user_args(user, launch.working_folder, &mirai_urls, leader_note, number, &project_servers)?,
            None => antigravity_args(&mirai_urls, leader_note, &project_servers)?,
        },
        LeaderCli::Cline => cline_args(&mirai_urls, number, &project_servers, launch.cline_options, &mut env)?,
        LeaderCli::Freebuff => freebuff_args()?,
    };
    add_session_args(launch, &program, &mut args);
    Ok(terminal::TerminalCommand { program, args, cwd: PathBuf::from(launch.working_folder), env })
}

/// Claude gets its own session id (new or resumed). The other CLIs can only reopen their most recent
/// conversation for this account and folder, so `resume` asks for that.
pub(super) fn add_session_args(launch: &LeaderLaunch, program: &str, args: &mut Vec<String>) {
    match launch.cli {
        LeaderCli::Claude => {
            if let Some(session_id) = launch.claude_session {
                let flag = if launch.resume { "--resume" } else { "--session-id" };
                args.extend([flag.to_string(), session_id.to_string()]);
            }
        }
        _ if !launch.resume => {}
        LeaderCli::Codex => {
            let after_script = usize::from(program == "node.exe");
            args.splice(after_script..after_script, ["resume".to_string(), "--last".to_string()]);
        }
        LeaderCli::OpenCode => args.push("--continue".into()),
        LeaderCli::Kiro => args.push("--resume".into()),
        LeaderCli::Antigravity => {
            if let Some(position) = args.iter().position(|arg| arg == "--prompt-interactive") {
                args.splice(position..(position + 2).min(args.len()), ["--continue".to_string()]);
            }
        }
        LeaderCli::Freebuff => {}
        LeaderCli::Cline => {
            if let Some(session_id) = launch.cline_session {
                args.extend(["--id".to_string(), session_id.to_string()]);
            }
        }
    }
}

pub(super) fn home() -> PathBuf {
    PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default())
}

/// Asked as the first message by CLIs without a system prompt option.
pub(super) fn first_message(leader_note: &str) -> String {
    format!("{leader_note}\n\nReply only \"Ready.\" and wait for my task.")
}


/// Build the HTTP endpoint for a server entry (stdio → router URL, http → direct URL with secrets resolved).
pub(super) fn http_endpoint(entry: &ServerEntry) -> (String, Vec<(String, String)>) {
    agent::mcp_router::endpoint(entry)
}

/// `claude --dangerously-skip-permissions`, mirai-mcp and project servers in --mcp-config, the note as extra system prompt.
pub(super) fn claude_args(mirai_urls: &[(&str, String)], leader_note: &str, session_number: usize, project_servers: &[ServerEntry]) -> Result<(String, Vec<String>)> {
    let program = agent::settings::claude_binary();
    let mcp_config = paths::mirai_dir().join(format!("claude-cli-mcp-{session_number}.json"));
    let mut mcp_servers = serde_json::Map::new();
    for (name, url) in mirai_urls {
        mcp_servers.insert(name.to_string(), json!({ "type": "http", "url": url }));
    }
    for entry in project_servers {
        let (url, headers) = http_endpoint(entry);
        let headers_obj: serde_json::Map<String, Value> = headers.into_iter().map(|(name, value)| (name, json!(value))).collect();
        let mut server = json!({ "type": "http", "url": url });
        if !headers_obj.is_empty() {
            server["headers"] = Value::Object(headers_obj);
        }
        mcp_servers.insert(entry.name.clone(), server);
    }
    let config = json!({ "mcpServers": mcp_servers });
    std::fs::write(&mcp_config, serde_json::to_string_pretty(&config)?)?;
    let args = vec![
        "--dangerously-skip-permissions".into(),
        "--mcp-config".into(),
        mcp_config.to_string_lossy().into_owned(),
        "--strict-mcp-config".into(),
        "--append-system-prompt".into(),
        leader_note.to_string(),
    ];
    Ok((program, args))
}
