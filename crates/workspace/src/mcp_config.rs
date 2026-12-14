//! Reads and writes the servers in `~/.mirai/mcp.json` for the MCP servers settings page.

use anyhow::{Context, Result, bail};
use serde_json::{Map, Value, json};

/// "-y @scope/pkg --flag" into separate arguments; double quotes keep a space inside one argument.
pub(crate) fn split_args(text: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    for character in text.chars() {
        match character {
            '"' => in_quotes = !in_quotes,
            character if character.is_whitespace() && !in_quotes => {
                if !current.is_empty() {
                    args.push(std::mem::take(&mut current));
                }
            }
            character => current.push(character),
        }
    }
    if !current.is_empty() {
        args.push(current);
    }
    args
}

pub(crate) fn join_args(args: &[String]) -> String {
    args.iter().map(|arg| if arg.contains(char::is_whitespace) { format!("\"{arg}\"") } else { arg.clone() }).collect::<Vec<_>>().join(" ")
}

/// KEY=value lines into a JSON map; blank lines and # comments are skipped.
pub(crate) fn parse_env(text: &str) -> Map<String, Value> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .filter_map(|line| line.split_once('='))
        .map(|(key, value)| (key.trim().to_string(), json!(value.trim())))
        .filter(|(key, _)| !key.is_empty())
        .collect()
}

pub(crate) fn env_lines(pairs: &[(String, String)]) -> String {
    pairs.iter().map(|(key, value)| format!("{key}={value}")).collect::<Vec<_>>().join("\n")
}

fn read_config() -> Result<Value> {
    agent::mcp_router::ensure_config_file();
    let text = std::fs::read_to_string(agent::mcp_router::config_path()).context("read mcp.json")?;
    serde_json::from_str(&text).context("mcp.json is not valid JSON")
}

fn write_config(config: &Value) -> Result<()> {
    let path = agent::mcp_router::config_path();
    let temporary = path.with_extension("json.tmp");
    std::fs::write(&temporary, serde_json::to_vec_pretty(config)?)?;
    std::fs::rename(temporary, path)?;
    Ok(())
}

fn servers_of(config: &mut Value) -> Result<&mut Map<String, Value>> {
    if !config.get("mcpServers").is_some_and(Value::is_object) {
        config["mcpServers"] = json!({});
    }
    config["mcpServers"].as_object_mut().context("mcpServers is not an object")
}

/// Adds a server, or replaces `old_name`'s settings (keeps its blockedTools and any other fields).
pub(crate) fn write_server(old_name: Option<&str>, name: &str, spec: Value) -> Result<()> {
    let mut config = read_config()?;
    let servers = servers_of(&mut config)?;
    if servers.contains_key(name) && old_name != Some(name) {
        bail!("A server named {name} already exists.");
    }
    let mut merged = old_name.and_then(|old| servers.get(old)).and_then(Value::as_object).cloned().unwrap_or_default();
    for key in ["command", "args", "env", "url", "headers"] {
        merged.remove(key);
    }
    if let Some(fields) = spec.as_object() {
        merged.extend(fields.clone());
    }
    if let Some(old) = old_name {
        servers.remove(old);
    }
    servers.insert(name.to_string(), Value::Object(merged));
    write_config(&config)
}

pub(crate) fn remove_server(name: &str) -> Result<()> {
    let mut config = read_config()?;
    servers_of(&mut config)?.remove(name);
    write_config(&config)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_quoted_args() {
        assert_eq!(split_args(r#"-y "my pkg" --flag"#), vec!["-y", "my pkg", "--flag"]);
    }

    #[test]
    fn parses_env_lines() {
        let env = parse_env("A=1\n# note\nB = two\n");
        assert_eq!(env.len(), 2);
        assert_eq!(env["B"], json!("two"));
    }
}
