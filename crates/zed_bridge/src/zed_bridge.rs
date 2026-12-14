//! Mirai ↔ Zed, without a Zed extension (Zed is moving MCP and agent extensions to registries and settings).
//! - mirai-mcp goes into Zed's `context_servers` by URL, so Zed's agent (any model) can run Mirai.
//! - The Kaggle mini worker goes into Zed's `agent_servers` as a custom ACP agent.
//! - Files open in Zed through its CLI.
//! Zed's settings.json is JSONC with the user's comments, so it is never re-serialized: the entries are inserted
//! as text after the first `{`, only when neither key exists yet (a backup is written first).

use anyhow::{Context, Result, bail};
use std::path::PathBuf;

pub fn settings_path() -> PathBuf {
    PathBuf::from(std::env::var("APPDATA").unwrap_or_default()).join("Zed").join("settings.json")
}

pub fn mirai_mcp_url() -> String {
    format!("http://127.0.0.1:{}/mcp", paths::mcp_port())
}

/// The JSON lines Mirai adds to Zed's settings (also shown to copy by hand).
pub fn settings_snippet() -> String {
    let mirai_exe = std::env::current_exe().map(|path| path.to_string_lossy().replace('\\', "\\\\")).unwrap_or_else(|_| "mirai.exe".into());
    format!(
        "  \"context_servers\": {{\n    \"mirai\": {{ \"url\": \"{}\" }}\n  }},\n  \"agent_servers\": {{\n    \"Mirai Kaggle mini\": {{ \"type\": \"custom\", \"command\": \"{mirai_exe}\", \"args\": [\"mini-acp\"], \"env\": {{}} }}\n  }},\n",
        mirai_mcp_url()
    )
}

pub fn is_connected() -> bool {
    std::fs::read_to_string(settings_path()).map(|text| text.contains(&mirai_mcp_url())).unwrap_or(false)
}

/// Adds Mirai to Zed's settings. Refuses (with the snippet to paste) when Zed already has either key.
pub fn connect() -> Result<String> {
    let path = settings_path();
    let text = std::fs::read_to_string(&path).unwrap_or_else(|_| "{\n}\n".into());
    if text.contains(&mirai_mcp_url()) {
        return Ok("already connected".into());
    }
    if text.contains("\"context_servers\"") || text.contains("\"agent_servers\"") {
        bail!("Zed's settings already have context_servers or agent_servers; add these lines inside them by hand:\n{}", settings_snippet());
    }
    let new_text = insert_after_first_brace(&text, &settings_snippet()).context("Zed's settings.json has no opening {")?;
    if path.exists() {
        std::fs::copy(&path, path.with_extension("json.bak-mirai")).context("back up Zed settings")?;
    }
    std::fs::create_dir_all(path.parent().context("settings folder")?)?;
    std::fs::write(&path, new_text)?;
    Ok(format!("added mirai-mcp and the Kaggle mini agent to {} (backup: settings.json.bak-mirai)", path.display()))
}

fn insert_after_first_brace(text: &str, insert: &str) -> Option<String> {
    let position = text.find('{')? + 1;
    Some(format!("{}\n{}{}", &text[..position], insert, text[position..].trim_start_matches('\n')))
}

/// Zed's CLI (`bin\zed.exe`), found next to the usual install or on PATH.
fn zed_cli() -> PathBuf {
    let installed = PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_default()).join("Programs").join("Zed").join("bin").join("zed.exe");
    if installed.exists() { installed } else { PathBuf::from("zed.exe") }
}

/// Opens a file or folder in Zed (the running window when there is one).
pub fn open_in_zed(path: &str) -> Result<()> {
    std::process::Command::new(zed_cli()).arg(path).spawn().context("start Zed's CLI")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inserts_after_the_first_brace_and_keeps_comments() {
        let text = "// my settings\n{\n  \"theme\": \"One Dark\" // keep\n}\n";
        let merged = insert_after_first_brace(text, "  \"a\": 1,\n").unwrap();
        assert!(merged.starts_with("// my settings\n{\n  \"a\": 1,\n  \"theme\""));
        assert!(merged.contains("// keep"));
    }

    #[test]
    fn snippet_is_valid_json_inside_an_object() {
        let wrapped = format!("{{\n{}\"end\": true\n}}", settings_snippet());
        let value: serde_json::Value = serde_json::from_str(&wrapped).unwrap();
        assert_eq!(value["context_servers"]["mirai"]["url"], mirai_mcp_url());
        assert_eq!(value["agent_servers"]["Mirai Kaggle mini"]["args"][0], "mini-acp");
    }
}
