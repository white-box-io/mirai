use super::*;

/// Cheap, fast default model per provider (house rules: Gemini Flash low, Qwen3 Coder Next, gpt-6-luna).
pub(super) fn default_model_for(provider: &str) -> Option<String> {
    match provider {
        "agy" | "antigravity" => Some("gemini-4-hydrogen-medium".into()),
        "kiro" => Some("qwen3-coder-next".into()),
        "codex" => Some("gpt-6-luna".into()),
        "opencode" => Some("opencode/deepseek-v4.1-flash-free".into()),
        "freebuff" => Some("deepseek-v4.1-flash-fast".into()),
        _ => None,
    }
}

pub fn settings_path() -> PathBuf {
    paths::agents_file()
}

/// Build every agent: accounts from `agents.json`, Cline profiles, and the built-in
/// kaggle/fallback workers. A bad Cline profile is skipped with a warning.
pub fn load_agents() -> Result<Vec<AgentSpec>> {
    let path = settings_path();
    let text = std::fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
    let settings: Value = serde_json::from_str(&text).context("parse agents.json")?;
    let instances = settings
        .get("providerInstances")
        .and_then(Value::as_object)
        .context("agents.json has no providerInstances")?;

    let limits = active_limits(&settings);
    let mut agents: Vec<AgentSpec> = instances
        .iter()
        .filter(|(_, instance)| instance.get("enabled").and_then(Value::as_bool) != Some(false))
        .filter_map(|(id, instance)| to_agent_spec(id, instance))
        .map(|mut spec| {
            spec.limit = limits.get(&spec.id).cloned();
            spec
        })
        .collect();
    agents.extend(kaggle_mini_spec());
    agents.extend(mirai_agent_specs());
    if claude_chat_enabled(&settings) {
        agents.extend(claude_chat_spec());
    }
    // Cline profiles from agents.json (may be empty: missing file or no cline_profiles key).
    if let Ok(cline_configs) = crate::cline_config::load_cline_configs() {
        for config in cline_configs {
            match crate::cline_config::to_agent_spec(&config) {
                Ok(spec) => agents.push(spec),
                Err(e) => eprintln!("Warning: Skipped Cline profile '{}': {}", config.id, e),
            }
        }
    }
    // Auto-detected Cline worker stays as fallback even when profiles are defined.
    agents.extend(cline_worker_spec());
    agents.sort_by(|left, right| (left.provider.as_str(), left.id.as_str()).cmp(&(right.provider.as_str(), right.id.as_str())));
    Ok(agents)
}

/// Accounts switched off (`enabled: false`): id, display name, provider. Shown under "Hidden" in Settings.
pub fn hidden_agents() -> Vec<(String, String, String)> {
    let Ok(text) = std::fs::read_to_string(settings_path()) else { return Vec::new() };
    let Ok(settings) = serde_json::from_str::<Value>(&text) else { return Vec::new() };
    let Some(instances) = settings.get("providerInstances").and_then(Value::as_object) else { return Vec::new() };
    let mut hidden: Vec<(String, String, String)> = instances
        .iter()
        .filter(|(_, instance)| instance.get("enabled").and_then(Value::as_bool) == Some(false))
        .filter_map(|(id, instance)| to_agent_spec(id, instance))
        .map(|spec| (spec.id, spec.display_name, spec.provider))
        .collect();
    if claude_chat_installed() && !claude_chat_enabled(&settings) {
        hidden.push((CLAUDE_CHAT_ID.into(), "Claude (chat)".into(), "claude".into()));
    }
    hidden.sort();
    hidden
}

/// Hides an account (`enabled: false`) or shows it again, keeping every other key of agents.json.
/// The built-in Claude chat account keeps its flag in the top-level `claudeChat` key.
pub fn set_agent_hidden(agent_id: &str, hidden: bool) -> Result<()> {
    let path = settings_path();
    let text = std::fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
    let mut settings: Value = serde_json::from_str(&text).context("parse agents.json")?;
    if agent_id == CLAUDE_CHAT_ID {
        set_claude_chat_flag(&mut settings, hidden)?;
    } else {
        let instance = settings.pointer_mut(&format!("/providerInstances/{agent_id}")).and_then(Value::as_object_mut).with_context(|| format!("no account '{agent_id}' in agents.json"))?;
        if hidden {
            instance.insert("enabled".into(), Value::Bool(false));
        } else {
            instance.remove("enabled");
        }
    }
    let temporary = path.with_extension("json.tmp");
    std::fs::write(&temporary, serde_json::to_string_pretty(&settings)?)?;
    std::fs::rename(&temporary, &path)?;
    Ok(())
}

pub const CLAUDE_CHAT_ID: &str = "claude-chat";

fn set_claude_chat_flag(settings: &mut Value, hidden: bool) -> Result<()> {
    let root = settings.as_object_mut().context("agents.json is not an object")?;
    root.insert("claudeChat".into(), serde_json::json!({ "enabled": !hidden }));
    Ok(())
}

/// Default on: only an explicit `"claudeChat": {"enabled": false}` switches it off.
pub(super) fn claude_chat_enabled(settings: &Value) -> bool {
    settings.pointer("/claudeChat/enabled").and_then(Value::as_bool) != Some(false)
}

fn claude_chat_script() -> PathBuf {
    PathBuf::from(r"C:\Program Files\nodejs\node_modules\@agentclientprotocol\claude-agent-acp\dist\index.js")
}

pub fn claude_chat_installed() -> bool {
    claude_chat_script().exists()
}

/// The built-in Claude chat account (claude-agent-acp). Only when the adapter JS is installed.
pub(super) fn claude_chat_spec() -> Option<AgentSpec> {
    let script = claude_chat_script();
    if !script.exists() {
        return None;
    }
    let node = node_binary();
    Some(AgentSpec {
        id: "claude-chat".into(),
        provider: "claude".into(),
        display_name: "Claude (chat)".into(),
        command: node,
        args: vec![script.to_string_lossy().into_owned()],
        environment: Vec::new(),
        windows_user: None,
        protocol: Protocol::Acp,
        default_model: None,
        limit: None,
        terminal_only: false,
        cline_thinking: None,
        cline_compaction: None,
        cline_auto_approve: None,
        cline_binary_path: None,
    })
}

/// Folders npm may install global packages into: the Node install, the per-user prefix (the default
/// without admin rights), `npm_config_prefix`, and every PATH folder (nvm, fnm, volta, scoop put shims there).
pub fn npm_folders() -> Vec<PathBuf> {
    let mut folders = vec![PathBuf::from(r"C:\Program Files\nodejs")];
    folders.extend(std::env::var("APPDATA").ok().map(|app_data| PathBuf::from(app_data).join("npm")));
    folders.extend(std::env::var("npm_config_prefix").ok().map(PathBuf::from));
    folders.extend(path_folders());
    folders
}

pub(super) fn path_folders() -> Vec<PathBuf> {
    std::env::var("PATH").unwrap_or_default().split(';').map(str::trim).filter(|folder| !folder.is_empty()).map(PathBuf::from).collect()
}

pub(super) fn home_folder() -> PathBuf {
    PathBuf::from(std::env::var("USERPROFILE").unwrap_or_else(|_| ".".into()))
}

/// The first program that exists: `known_paths`, then `<npm folder>/node_modules/<package_path>`,
/// then `<name>.exe` and `<name>.cmd` on PATH. Falls back to `<name>.exe` so the error names the program.
pub fn find_program(name: &str, known_paths: &[PathBuf], package_path: Option<&str>) -> String {
    let in_packages = package_path.into_iter().flat_map(|package_path| npm_folders().into_iter().map(move |folder| folder.join("node_modules").join(package_path)));
    let on_path = path_folders().into_iter().flat_map(|folder| [folder.join(format!("{name}.exe")), folder.join(format!("{name}.cmd"))]);
    known_paths
        .iter()
        .cloned()
        .chain(in_packages)
        .chain(on_path)
        .find(|candidate| candidate.is_file())
        .map(|found| found.to_string_lossy().into_owned())
        .unwrap_or_else(|| format!("{name}.exe"))
}

/// True for a full path that exists, or a bare name found in a PATH folder.
pub fn program_exists(program: &str) -> bool {
    let path = PathBuf::from(program);
    if path.is_absolute() {
        return path.is_file();
    }
    path_folders().iter().any(|folder| folder.join(program).is_file())
}

pub fn node_binary() -> String {
    find_program("node", &[PathBuf::from(r"C:\Program Files\nodejs\node.exe")], None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn claude_chat_is_on_unless_switched_off() {
        assert!(claude_chat_enabled(&serde_json::json!({})));
        assert!(claude_chat_enabled(&serde_json::json!({ "claudeChat": { "enabled": true } })));
        assert!(!claude_chat_enabled(&serde_json::json!({ "claudeChat": { "enabled": false } })));
    }

    #[::core::prelude::v1::test]
    fn switching_off_keeps_other_keys() {
        let mut settings = serde_json::json!({ "providerInstances": {}, "other": 1 });
        set_claude_chat_flag(&mut settings, true).unwrap();
        assert!(!claude_chat_enabled(&settings));
        assert_eq!(settings["other"], 1);
        set_claude_chat_flag(&mut settings, false).unwrap();
        assert!(claude_chat_enabled(&settings));
    }
}
