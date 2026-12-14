//! The Kaggle-hosted model (Ollama behind a Cloudflare tunnel) as an OpenCode provider.
//! Only `provider.kaggle.options.baseURL` and `.apiKey` in the global OpenCode config change
//! when the user moves to another Kaggle account. The key is never shown or logged.

use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::path::PathBuf;

pub const MODEL_ID: &str = "kaggle/qwen3.8:27b";

pub fn config_path() -> PathBuf {
    PathBuf::from(std::env::var("USERPROFILE").unwrap_or_else(|_| ".".into())).join(".config").join("opencode").join("opencode.json")
}

#[derive(Debug, Clone, Default)]
pub struct KaggleStatus {
    pub base_url: String,
    pub has_key: bool,
    /// HTTP status of `<base>/models` with the key, and without it. None = not checked or unreachable.
    pub with_key: Option<u16>,
    pub without_key: Option<u16>,
}

impl KaggleStatus {
    pub fn healthy(&self) -> bool {
        self.with_key == Some(200) && self.without_key == Some(401)
    }

    pub fn to_json(&self) -> Value {
        json!({
            "baseUrl": self.base_url,
            "hasKey": self.has_key,
            "withKey": self.with_key,
            "withoutKey": self.without_key,
            "healthy": self.healthy(),
            "model": MODEL_ID,
        })
    }
}

fn read_config() -> Result<Value> {
    let text = std::fs::read_to_string(config_path()).context("read opencode.json")?;
    serde_json::from_str(&text).context("opencode.json is not valid JSON")
}

/// (base url, api key) of the kaggle provider. The key is never logged.
pub fn current() -> Result<(String, String)> {
    let config = read_config()?;
    let options = config.pointer("/provider/kaggle/options").context("no kaggle provider in opencode.json")?;
    let text = |key: &str| options.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
    Ok((text("baseURL"), text("apiKey")))
}

/// Read the config and test the endpoint (blocking; call from a worker thread).
pub fn status() -> Result<KaggleStatus> {
    let (base_url, api_key) = current()?;
    Ok(KaggleStatus {
        with_key: http_status(&format!("{base_url}/models"), Some(&api_key)),
        without_key: http_status(&format!("{base_url}/models"), None),
        has_key: !api_key.is_empty(),
        base_url,
    })
}

/// "BASE_URL=https://x/v1 API_KEY=abc" (any order, spaces or new lines, quotes allowed).
pub fn parse_pasted(text: &str) -> Option<(String, String)> {
    let value_of = |name: &str| -> Option<String> {
        let start = text.find(&format!("{name}="))? + name.len() + 1;
        let value: String = text[start..].chars().take_while(|character| !character.is_whitespace() && *character != ',').collect();
        let value = value.trim_matches(|character| character == '"' || character == '\'').to_string();
        (!value.is_empty()).then_some(value)
    };
    Some((value_of("BASE_URL")?, value_of("API_KEY")?))
}

/// Base url ends with /v1 (added if missing, trailing slash dropped).
pub fn clean_base_url(base_url: &str) -> Result<String> {
    let trimmed = base_url.trim().trim_end_matches('/');
    if !trimmed.starts_with("https://") && !trimmed.starts_with("http://") {
        bail!("base url must start with https://");
    }
    Ok(if trimmed.ends_with("/v1") { trimmed.to_string() } else { format!("{trimmed}/v1") })
}

/// Replace only baseURL and apiKey (backup first, atomic write), then test the endpoint.
pub fn switch(base_url: &str, api_key: &str) -> Result<KaggleStatus> {
    let base_url = clean_base_url(base_url)?;
    let api_key = api_key.trim();
    if api_key.is_empty() {
        bail!("api key is empty");
    }
    let path = config_path();
    let mut config = read_config()?;
    let options = config.pointer_mut("/provider/kaggle/options").context("no kaggle provider in opencode.json")?;
    options["baseURL"] = json!(base_url);
    options["apiKey"] = json!(api_key);
    let backup = path.with_extension("json.bak-mirai");
    std::fs::copy(&path, &backup).context("backup opencode.json")?;
    if let Err(failure) = write_config(&path, &config) {
        return Err(failure.context(restore_note(&path, &backup)));
    }
    match status() {
        Ok(checked) => Ok(checked),
        Err(failure) => Err(failure.context(format!("Kaggle check failed after the switch; {}", restore_note(&path, &backup)))),
    }
}

fn write_config(path: &std::path::Path, config: &Value) -> Result<()> {
    let temporary = path.with_extension("json.mirai-tmp");
    let written = std::fs::write(&temporary, serde_json::to_string_pretty(config)? + "\n").context("write opencode.json");
    if let Err(failure) = written {
        let _ = std::fs::remove_file(&temporary);
        return Err(failure);
    }
    std::fs::rename(&temporary, path).context("replace opencode.json").inspect_err(|_| {
        let _ = std::fs::remove_file(&temporary);
    })
}

/// Puts the backup back and says whether that worked.
fn restore_note(path: &std::path::Path, backup: &std::path::Path) -> String {
    match std::fs::copy(backup, path) {
        Ok(_) => "the previous Kaggle config was restored".to_string(),
        Err(restore_failure) => format!("restoring the previous config also failed: {restore_failure}"),
    }
}

/// HTTP status code via curl.exe (ships with Windows 10). The key goes in a header file, not the command line.
fn http_status(url: &str, api_key: Option<&str>) -> Option<u16> {
    let header_file = std::env::temp_dir().join(format!("mirai-kaggle-{}.txt", std::process::id()));
    let mut command = std::process::Command::new("curl.exe");
    command.args(["-s", "-o", "NUL", "-w", "%{http_code}", "--max-time", "15"]);
    if let Some(api_key) = api_key {
        std::fs::write(&header_file, format!("Authorization: Bearer {api_key}\n")).ok()?;
        command.arg("-H").arg(format!("@{}", header_file.display()));
    }
    command.arg(url);
    crate::orchestration::hide_window(&mut command);
    let output = command.output().ok();
    let _ = std::fs::remove_file(&header_file);
    let code: u16 = String::from_utf8_lossy(&output?.stdout).trim().parse().ok()?;
    (code != 0).then_some(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_pasted_url_and_key() {
        let pasted = "READY\nBASE_URL=https://a-b.trycloudflare.com/v1\nAPI_KEY=\"k-123\"\n";
        assert_eq!(parse_pasted(pasted), Some(("https://a-b.trycloudflare.com/v1".into(), "k-123".into())));
        assert_eq!(parse_pasted("API_KEY=x BASE_URL=https://h"), Some(("https://h".into(), "x".into())));
        assert_eq!(parse_pasted("BASE_URL=https://h"), None);
    }

    #[test]
    fn base_url_gets_v1() {
        assert_eq!(clean_base_url("https://h/").unwrap(), "https://h/v1");
        assert_eq!(clean_base_url("https://h/v1/").unwrap(), "https://h/v1");
        assert!(clean_base_url("h.com").is_err());
    }
}
