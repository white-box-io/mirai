//! Add an account from inside the app. Writes a new provider instance to `~/.mirai/agents.json`
//! (backup first, atomic replace, all other fields untouched) and opens the provider's login
//! in a new Windows Terminal tab. Each account gets its own data folder, like the existing ones.

use anyhow::{bail, Context, Result};
use serde_json::{json, Map, Value};
use std::path::PathBuf;

use crate::settings::settings_path;

/// Providers that can be added here. Antigravity ("agy") runs as its own Windows user, so its login
/// first creates that user (one admin prompt), then opens `agy` signed in as it.
pub const ADDABLE_PROVIDERS: [&str; 7] = ["codex", "opencode", "mirai-opencode", "kiro", "qoder", "agy", "freebuff"];

const AGY_ACCOUNT_SCRIPT: &str = include_str!("agy-account.ps1");

pub struct NewAccount {
    pub id: String,
    pub login_program: String,
    pub login_args: Vec<String>,
    pub environment: Vec<(String, String)>,
}

fn home() -> String {
    std::env::var("USERPROFILE").unwrap_or_else(|_| ".".into()).replace('\\', "/")
}

pub fn add_account(provider: &str, email: &str) -> Result<NewAccount> {
    let path = settings_path();
    let text = std::fs::read_to_string(&path).context("read agents.json")?;
    let mut settings: Value = serde_json::from_str(&text).context("parse agents.json")?;
    let instances = settings.get_mut("providerInstances").and_then(Value::as_object_mut).context("no providerInstances")?;

    let number = next_free_number(instances, provider);
    let (id, entry, account) = new_entry(provider, number, email)?;
    instances.insert(id.clone(), entry);

    write_settings_with_backup(&path, &settings)?;
    for (name, folder) in &account.environment {
        if name == "AGY_WINDOWS_USER" {
            continue;
        }
        let folder = PathBuf::from(folder);
        let folder = if folder.extension().is_some() { folder.parent().map(PathBuf::from).unwrap_or(folder) } else { folder };
        let _ = std::fs::create_dir_all(&folder);
    }
    Ok(NewAccount { id, ..account })
}

/// Remove an account from `~/.mirai/agents.json` (backup first, atomic replace).
/// Leaves the account's local data folder intact on disk so re-adding reuses it.
pub fn remove_account(agent_id: &str) -> Result<()> {
    let path = settings_path();
    let text = std::fs::read_to_string(&path).context("read agents.json")?;
    let mut settings: Value = serde_json::from_str(&text).context("parse agents.json")?;
    let instances = settings.get_mut("providerInstances").and_then(Value::as_object_mut).context("no providerInstances")?;
    if instances.remove(agent_id).is_none() {
        bail!("account {agent_id} not found");
    }
    write_settings_with_backup(&path, &settings)
}

fn write_settings_with_backup(path: &std::path::Path, settings: &Value) -> Result<()> {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|elapsed| elapsed.as_secs()).unwrap_or(0);
    std::fs::copy(path, path.with_extension(format!("json.bak-{stamp}"))).context("backup agents.json")?;
    let temporary = path.with_extension("json.tmp");
    std::fs::write(&temporary, serde_json::to_string_pretty(settings)? + "\n")?;
    std::fs::rename(&temporary, path).context("replace agents.json")?;
    Ok(())
}

/// Lowest number not used yet by this provider's instance ids (codex-07, qoder-acct3, antigravity-cli-08, …).
fn next_free_number(instances: &Map<String, Value>, provider: &str) -> u32 {
    let prefix = match provider {
        "qoder" => "qoder-acct".to_string(),
        "agy" => "antigravity-cli-".to_string(),
        _ => format!("{provider}-"),
    };
    let used: Vec<u32> = instances.keys().filter_map(|id| id.strip_prefix(&prefix)?.parse().ok()).collect();
    (2..).find(|number| !used.contains(number)).unwrap_or(99)
}

struct EntryParts {
    id: String,
    display_name: String,
    driver: &'static str,
    environment: Vec<(String, String)>,
    config: Option<Value>,
    login_program: String,
    login_args: Vec<String>,
}

fn entry_parts(provider: &str, number: u32, email: &str) -> Result<EntryParts> {
    let home = home();
    let label = |name: &str| format!("{name} {number:02} · {email}");
    let args = |list: &[&str]| list.iter().map(|arg| arg.to_string()).collect::<Vec<String>>();
    Ok(match provider {
        "codex" => EntryParts {
            id: format!("codex-{number:02}"),
            display_name: label("Codex"),
            driver: "codex",
            environment: vec![("CODEX_HOME".into(), format!("{home}/.codex-acct{number}"))],
            config: None,
            login_program: crate::settings::codex_binary(),
            login_args: args(&["login"]),
        },
        "opencode" => EntryParts {
            id: format!("opencode-{number:02}"),
            display_name: label("OpenCode"),
            driver: "opencode",
            environment: vec![("XDG_DATA_HOME".into(), format!("{home}/.opencode-{number:02}"))],
            config: None,
            login_program: crate::settings::opencode_binary(),
            login_args: args(&["auth", "login"]),
        },
        "mirai-opencode" => EntryParts {
            id: format!("mirai-opencode-{number:02}"),
            display_name: label("Mirai OpenCode"),
            driver: "mirai-opencode",
            environment: vec![("XDG_DATA_HOME".into(), format!("{home}/.mirai-opencode-{number:02}"))],
            config: None,
            login_program: crate::settings::mirai_opencode_binary(),
            login_args: args(&["auth", "login"]),
        },
        "kiro" => {
            let root = format!("{home}/.kiro-acct{number:02}");
            let kiro = crate::settings::kiro_binary();
            EntryParts {
                id: format!("kiro-{number:02}"),
                display_name: label("Kiro"),
                driver: "acpRegistry",
                environment: vec![
                    ("KIRO_DATA_DIR".into(), format!("{root}/data")),
                    ("KIRO_HOME".into(), format!("{root}/home")),
                    ("KIRO_TEST_DB_PATH".into(), format!("{root}/local/data.sqlite3")),
                ],
                config: Some(json!({ "source": "local", "commandPath": kiro, "commandArgs": ["acp", "--agent-engine=v3"] })),
                login_program: kiro,
                login_args: args(&["login"]),
            }
        }
        "qoder" => {
            let qoder = format!("{home}/.qoder/bin/qodercli/qodercli.exe");
            EntryParts {
                id: format!("qoder-acct{number}"),
                display_name: format!("Qoder acct{number} · {email}"),
                driver: "acpRegistry",
                environment: vec![("QODER_CONFIG_DIR".into(), format!("{home}/.qoder-acct{number}"))],
                config: Some(json!({ "source": "local", "commandPath": qoder, "commandArgs": ["--acp"] })),
                login_program: qoder,
                login_args: args(&["login"]),
            }
        }
        "agy" => {
            let windows_user = format!("agy{number:02}");
            let script = paths::mirai_dir().join("scripts").join("agy-account.ps1");
            std::fs::create_dir_all(paths::mirai_dir().join("scripts"))?;
            std::fs::write(&script, AGY_ACCOUNT_SCRIPT)?;
            EntryParts {
                id: format!("antigravity-cli-{number:02}"),
                display_name: label("Antigravity CLI"),
                driver: "acpRegistry",
                environment: vec![
                    ("USERPROFILE".into(), format!("{home}/.agy-home-{number:02}")),
                    ("HOME".into(), format!("{home}/.agy-home-{number:02}")),
                    ("AGY_WINDOWS_USER".into(), windows_user.clone()),
                ],
                config: Some(json!({ "source": "local", "commandPath": crate::settings::agy_binary(), "commandArgs": ["acp"] })),
                login_program: "powershell.exe".into(),
                login_args: vec![
                    "-NoProfile".into(),
                    "-ExecutionPolicy".into(),
                    "Bypass".into(),
                    "-File".into(),
                    script.to_string_lossy().into_owned(),
                    "-UserName".into(),
                    windows_user,
                ],
            }
        }
        "freebuff" => EntryParts {
            id: format!("freebuff-{number:02}"),
            display_name: label("Freebuff"),
            driver: "freebuff",
            environment: vec![("FREEBUFF_HOME".into(), format!("{home}/.freebuff-acct{number:02}"))],
            config: None,
            login_program: crate::settings::freebuff_binary(),
            login_args: args(&["login"]),
        },
        other => bail!("{other} accounts cannot be added here"),
    })
}

fn new_entry(provider: &str, number: u32, email: &str) -> Result<(String, Value, NewAccount)> {
    let parts = entry_parts(provider, number, email)?;
    let environment_json: Value = parts.environment.iter().map(|(name, value)| json!({ "name": name, "value": value, "sensitive": false })).collect();
    let mut entry = json!({ "driver": parts.driver, "displayName": parts.display_name, "environment": environment_json, "enabled": true });
    if let Some(config) = parts.config {
        entry["config"] = config;
    }
    let account = NewAccount { id: parts.id.clone(), login_program: parts.login_program, login_args: parts.login_args, environment: parts.environment };
    Ok((parts.id, entry, account))
}

/// The login for an account already in agents.json, using its own saved environment.
pub fn login_for(agent_id: &str) -> Result<NewAccount> {
    let text = std::fs::read_to_string(settings_path()).context("read agents.json")?;
    let settings: Value = serde_json::from_str(&text).context("parse agents.json")?;
    let entry = settings.get("providerInstances").and_then(|instances| instances.get(agent_id)).context("account not found")?;
    let environment: Vec<(String, String)> = entry
        .get("environment")
        .and_then(Value::as_array)
        .map(|list| list.iter().filter_map(|item| Some((item.get("name")?.as_str()?.to_string(), item.get("value")?.as_str()?.to_string()))).collect())
        .unwrap_or_default();
    let (provider, number) = provider_and_number(agent_id).context("no login for this account")?;
    let mut parts = entry_parts(provider, number, "")?;
    if provider == "agy" {
        let windows_user = environment.iter().find(|(name, _)| name == "AGY_WINDOWS_USER").map(|(_, value)| value.clone()).context("no AGY_WINDOWS_USER")?;
        if let Some(last) = parts.login_args.last_mut() {
            *last = windows_user;
        }
    }
    Ok(NewAccount { id: agent_id.to_string(), login_program: parts.login_program, login_args: parts.login_args, environment })
}

fn provider_and_number(agent_id: &str) -> Option<(&'static str, u32)> {
    let prefixes = [("antigravity-cli-", "agy"), ("qoder-acct", "qoder"), ("codex-", "codex"), ("mirai-opencode-", "mirai-opencode"), ("opencode-", "opencode"), ("kiro-", "kiro"), ("freebuff-", "freebuff")];
    prefixes.iter().find_map(|(prefix, provider)| Some((*provider, agent_id.strip_prefix(prefix)?.parse().ok()?)))
}

pub fn has_login(agent_id: &str) -> bool {
    provider_and_number(agent_id).is_some()
}

/// Open the provider's login in a new Windows Terminal tab, with the account's data folder set.
pub fn open_login(account: &NewAccount) -> Result<()> {
    if !crate::settings::program_exists(&account.login_program) {
        anyhow::bail!("{} was not found on this PC. Install it first (for npm tools: npm install -g <package>), then try again.", account.login_program);
    }
    let mut command_text = String::new();
    let runs_as_own_user = account.environment.iter().any(|(name, _)| name == "AGY_WINDOWS_USER");
    if runs_as_own_user {
        command_text.push_str("set \"PSModulePath=\" && ");
    }
    for (name, value) in &account.environment {
        if runs_as_own_user {
            continue;
        }
        command_text.push_str(&format!("set \"{name}={value}\" && "));
    }
    command_text.push_str(&format!("\"{}\"", account.login_program));
    for arg in &account.login_args {
        command_text.push_str(&format!(" \"{arg}\""));
    }
    let title = format!("login {}", account.id);
    let in_windows_terminal = std::process::Command::new("wt.exe").args(["-w", "0", "new-tab", "--title", &title, "cmd", "/k", &command_text]).spawn();
    if in_windows_terminal.is_err() {
        // Windows 10 often has no Windows Terminal: open a plain console window instead.
        std::process::Command::new("cmd.exe").args(["/c", "start", &title, "cmd", "/k", &command_text]).spawn().context("open a console window for the login")?;
    }
    Ok(())
}
