use super::*;

pub(super) fn to_agent_spec(id: &str, instance: &Value) -> Option<AgentSpec> {
    let driver = instance.get("driver")?.as_str()?;
    let environment = environment_of(instance);
    let windows_user = windows_user_of(&environment);
    if let Some(user_name) = &windows_user {
        if let Err(problem) = crate::runas::check_password_file(user_name) {
            eprintln!("mirai: account {id}: {problem}");
        }
    }
    let (command, args) = match windows_user {
        Some(_) => agy_command(),
        None => launch_command(driver, instance)?,
    };
    let provider = provider_name(id, driver);
    Some(AgentSpec {
        id: id.to_string(),
        display_name: text_field(instance, "displayName").unwrap_or_else(|| id.to_string()).replace("Mirai-opencode", "Mirai OpenCode").replace("Mirai-OpenCode", "Mirai OpenCode"),
        windows_user,
        command,
        args,
        environment,
        protocol: if driver == "codex" { Protocol::Codex } else { Protocol::Acp },
        default_model: default_model_for(&provider),
        limit: None,
        terminal_only: provider == "freebuff",
        provider,
        cline_thinking: None,
        cline_compaction: None,
        cline_auto_approve: None,
        cline_binary_path: None,
    })
}

/// Antigravity CLI accounts each run as their own Windows user (own Google login).
pub(super) fn windows_user_of(environment: &[(String, String)]) -> Option<String> {
    environment.iter().find(|(name, _)| name == "AGY_WINDOWS_USER").map(|(_, value)| value.clone())
}

/// Long-running `agy acp`. Started as the account's Windows user by `runas.rs`.
pub(super) fn agy_command() -> (String, Vec<String>) {
    (agy_binary(), vec!["acp".into(), "--dangerously-skip-permissions".into()])
}

/// How to start an agent that speaks ACP over stdio.
pub(super) fn launch_command(driver: &str, instance: &Value) -> Option<(String, Vec<String>)> {
    match driver {
        "acpRegistry" => {
            let config = instance.get("config")?;
            let command = text_field(config, "commandPath")?;
            let args = config
                .get("commandArgs")
                .and_then(Value::as_array)
                .map(|items| items.iter().filter_map(|item| item.as_str().map(String::from)).collect())
                .unwrap_or_default();
            Some((command, args))
        }
        "opencode" => Some((opencode_binary(), vec!["acp".into()])),
        "mirai-opencode" => Some((mirai_opencode_binary(), vec!["acp".into()])),
        "codex" => Some((codex_binary(), vec!["app-server".into()])),
        "freebuff" => Some((freebuff_binary(), Vec::new())),
        _ => None,
    }
}

/// The real opencode.exe behind the npm `.cmd` shim, or the standalone install in `~/.opencode/bin`.
pub fn opencode_binary() -> String {
    find_program("opencode", &[home_folder().join(".opencode").join("bin").join("opencode.exe")], Some(r"opencode-ai\bin\opencode.exe"))
}

/// Our own OpenCode fork (`mirai-opencode.exe`), separate from the system `opencode`.
pub fn mirai_opencode_binary() -> String {
    if let Ok(path) = std::env::var("MIRAI_OPENCODE_BIN") {
        if !path.trim().is_empty() && PathBuf::from(&path).exists() {
            return path;
        }
    }
    home_folder().join(".mirai").join("bin").join("mirai-opencode.exe").to_string_lossy().to_string()
}

/// The native codex.exe behind the npm shim (skips a Node wrapper process per account).
pub fn codex_binary() -> String {
    find_program("codex", &[], Some(r"@openai\codex\node_modules\@openai\codex-win32-x64\vendor\x86_64-pc-windows-msvc\bin\codex.exe"))
}

pub fn claude_binary() -> String {
    find_program("claude", &[home_folder().join(".local").join("bin").join("claude.exe")], None)
}

pub fn kiro_binary() -> String {
    find_program("kiro-cli", &[home_folder().join("AppData").join("Local").join("Kiro-Cli").join("kiro-cli.exe")], None)
}

pub fn agy_binary() -> String {
    find_program("agy", &[home_folder().join("AppData").join("Local").join("agy").join("bin").join("agy.exe")], None)
}

/// The freebuff binary downloaded by the launcher to `~/.config/manicode/freebuff.exe`,
/// or `freebuff.exe` / `freebuff.cmd` on PATH (npm global shim).
pub fn freebuff_binary() -> String {
    find_program("freebuff", &[home_folder().join(".config").join("manicode").join("freebuff.exe")], None)
}

pub(super) fn provider_name(id: &str, driver: &str) -> String {
    let known = ["antigravity", "kiro", "qoder", "opencode", "codex", "qwen", "freebuff"];
    known
        .iter()
        .find(|name| id.starts_with(*name))
        .map(|name| if id.starts_with("antigravity-cli") { "agy".to_string() } else { name.to_string() })
        .unwrap_or_else(|| driver.to_string())
}

pub(super) fn environment_of(instance: &Value) -> Vec<(String, String)> {
    instance
        .get("environment")
        .and_then(Value::as_array)
        .map(|entries| {
            entries
                .iter()
                .filter_map(|entry| Some((text_field(entry, "name")?, text_field(entry, "value")?)))
                .collect()
        })
        .unwrap_or_default()
}

pub(super) fn text_field(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(String::from)
}
