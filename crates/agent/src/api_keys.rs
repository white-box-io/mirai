//! Model API keys (NVIDIA, DigitalOcean, any OpenAI-style service) as providers in the global
//! OpenCode config, so every OpenCode account sees their models. Two keys of one service become
//! `nvidia` and `nvidia-2`. Keys are never shown or logged, only `nvapi-…lYM7`.

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

pub struct Service {
    pub id: &'static str,
    pub name: &'static str,
    pub base_url: &'static str,
}

pub const SERVICES: [Service; 4] = [
    Service { id: "nvidia", name: "NVIDIA", base_url: "https://integrate.api.nvidia.com/v1" },
    // Not "openrouter": that id is OpenCode's own provider, which lists paid models too.
    Service { id: "or-free", name: "OpenRouter Free", base_url: "https://openrouter.ai/api/v1" },
    Service { id: "do", name: "DigitalOcean", base_url: "https://inference.do-ai.run/v1" },
    Service { id: "cloudflare", name: "Cloudflare", base_url: CLOUDFLARE_URL },
];

/// Workers AI; `{account}` is the Cloudflare account id.
const CLOUDFLARE_URL: &str = "https://api.cloudflare.com/client/v4/accounts/{account}/ai/v1";

pub fn cloudflare_url(account_id: &str) -> String {
    CLOUDFLARE_URL.replace("{account}", account_id.trim())
}

pub fn needs_account_id(service_id: &str) -> bool {
    service_id == "cloudflare"
}

/// Providers Mirai never lists here: Kaggle has its own tab.
const NOT_API_KEYS: [&str; 1] = ["kaggle"];

/// Model ids worth offering for coding: chat models from these families.
const CODING_FAMILIES: [&str; 10] = ["qwen", "coder", "deepseek", "kimi", "glm", "gpt-oss", "minimax", "nemotron", "devstral", "llama-4"];
/// Never offered: not chat models, or paid at list price on DigitalOcean.
const SKIPPED_WORDS: [&str; 11] = ["starcoder", "embed", "safety", "guard", "image", "whisper", "rerank", "anthropic", "claude", "gemini", "openai-gpt"];

#[derive(Debug, Clone)]
pub struct ApiKeyEntry {
    pub provider_id: String,
    pub base_url: String,
    pub key_hint: String,
    pub model_count: usize,
    /// Which login the key belongs to, e.g. an email; empty when not given.
    pub account: String,
}

/// Cloudflare's free Workers AI allowance, reset every day at 00:00 UTC.
pub const CLOUDFLARE_DAILY_NEURONS: f64 = 10_000.0;

/// Emails per provider id live in Mirai's own file; OpenCode's config only gets short names.
fn accounts_file() -> std::path::PathBuf {
    paths::mirai_dir().join("api_key_accounts.json")
}

fn read_accounts() -> serde_json::Map<String, Value> {
    std::fs::read_to_string(accounts_file()).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

fn write_accounts(accounts: &serde_json::Map<String, Value>) -> Result<()> {
    std::fs::create_dir_all(paths::mirai_dir())?;
    std::fs::write(accounts_file(), serde_json::to_string_pretty(accounts)?).context("save api_key_accounts.json")
}

/// `cloudflare` → "Cloudflare", `cloudflare-2` → "Cloudflare 2": what the model picker shows before the model.
pub fn provider_title(provider_id: &str) -> String {
    let (base, number) = match provider_id.rsplit_once('-') {
        Some((base, number)) if number.chars().all(|character| character.is_ascii_digit()) => (base, Some(number)),
        _ => (provider_id, None),
    };
    let name = SERVICES.iter().find(|service| service.id == base).map_or_else(|| base.to_string(), |service| service.name.to_string());
    match number {
        Some(number) => format!("{name} {number}"),
        None => name,
    }
}

/// `@cf/zai-org/glm-4.7-flash` → `glm-4.7-flash`.
fn short_model_name(model_id: &str) -> String {
    model_id.rsplit('/').next().unwrap_or(model_id).to_string()
}

fn model_entries(models: &[String]) -> serde_json::Map<String, Value> {
    models.iter().map(|model_id| (model_id.clone(), json!({ "name": short_model_name(model_id) }))).collect()
}

/// Keys saved by older builds carry long names ("cloudflare · me@gmail.com", "model (provider)"); make them short
/// and move the email to Mirai's file. Returns true when the config changed.
fn tidy_names(config: &mut Value) -> bool {
    let Some(providers) = config.get_mut("provider").and_then(Value::as_object_mut) else { return false };
    let mut accounts = read_accounts();
    let mut changed = false;
    for (provider_id, provider) in providers.iter_mut() {
        if !is_api_key_provider(provider_id, provider) {
            continue;
        }
        let title = provider_title(provider_id);
        let old_name = provider.get("name").and_then(Value::as_str).unwrap_or_default().to_string();
        if old_name != title {
            if let Some((_, email)) = old_name.split_once(" · ") {
                accounts.entry(provider_id.clone()).or_insert_with(|| json!(email));
            }
            provider["name"] = json!(title);
            changed = true;
        }
        let model_ids: Vec<String> = provider.get("models").and_then(Value::as_object).map(|models| models.keys().cloned().collect()).unwrap_or_default();
        let wanted = model_entries(&model_ids);
        if provider.get("models").and_then(Value::as_object) != Some(&wanted) {
            provider["models"] = Value::Object(wanted);
            changed = true;
        }
    }
    if changed {
        let _ = write_accounts(&accounts);
    }
    changed
}

pub fn key_hint(api_key: &str) -> String {
    let characters: Vec<char> = api_key.chars().collect();
    if characters.len() < 12 {
        return "…".into();
    }
    let start: String = characters[..6].iter().collect();
    let end: String = characters[characters.len() - 4..].iter().collect();
    format!("{start}…{end}")
}

fn read_config() -> Result<Value> {
    let text = std::fs::read_to_string(crate::kaggle::config_path()).context("read opencode.json")?;
    serde_json::from_str(&text).context("opencode.json is not valid JSON")
}

fn write_config(config: &Value) -> Result<()> {
    let path = crate::kaggle::config_path();
    std::fs::copy(&path, path.with_extension("json.bak-mirai")).context("backup opencode.json")?;
    let temporary = path.with_extension("json.mirai-tmp");
    std::fs::write(&temporary, serde_json::to_string_pretty(config)? + "\n")?;
    std::fs::rename(&temporary, &path).context("replace opencode.json")
}

fn is_api_key_provider(provider_id: &str, provider: &Value) -> bool {
    !NOT_API_KEYS.contains(&provider_id) && provider.pointer("/options/apiKey").and_then(Value::as_str).is_some_and(|key| !key.is_empty())
}

pub fn list() -> Result<Vec<ApiKeyEntry>> {
    let mut config = read_config()?;
    if tidy_names(&mut config) {
        write_config(&config)?;
    }
    let accounts = read_accounts();
    let account_of = |provider_id: &str| accounts.get(provider_id).and_then(Value::as_str).unwrap_or_default().to_string();
    let Some(providers) = config.get("provider").and_then(Value::as_object) else { return Ok(Vec::new()) };
    Ok(providers
        .iter()
        .filter(|(provider_id, provider)| is_api_key_provider(provider_id, provider))
        .map(|(provider_id, provider)| ApiKeyEntry {
            provider_id: provider_id.clone(),
            base_url: provider.pointer("/options/baseURL").and_then(Value::as_str).unwrap_or_default().to_string(),
            key_hint: key_hint(provider.pointer("/options/apiKey").and_then(Value::as_str).unwrap_or_default()),
            model_count: provider.get("models").and_then(Value::as_object).map_or(0, |models| models.len()),
            account: account_of(provider_id),
        })
        .collect())
}

/// `nvidia`, then `nvidia-2`, `nvidia-3`… whichever is free.
fn free_provider_id(service_id: &str, providers: &serde_json::Map<String, Value>) -> String {
    if !providers.contains_key(service_id) {
        return service_id.to_string();
    }
    (2..).map(|number| format!("{service_id}-{number}")).find(|candidate| !providers.contains_key(candidate)).unwrap_or_default()
}

pub fn is_coding_model(model_id: &str) -> bool {
    let lower = model_id.to_lowercase();
    CODING_FAMILIES.iter().any(|family| lower.contains(family)) && !SKIPPED_WORDS.iter().any(|word| lower.contains(word))
}

fn coding_models(base_url: &str, api_key: &str) -> Result<Vec<String>> {
    // Workers AI has no OpenAI-style /models; its catalog is /ai/models/search.
    let (url, list_pointer, id_field) = match base_url.strip_suffix("/ai/v1").filter(|_| base_url.contains("api.cloudflare.com")) {
        Some(account_url) => (format!("{account_url}/ai/models/search?task=Text%20Generation&per_page=500"), "/result", "name"),
        None => (format!("{base_url}/models"), "/data", "id"),
    };
    let reply = http_json(&url, api_key, None)?;
    let data = reply.pointer(list_pointer).and_then(Value::as_array).context("the service sent no model list")?;
    // OpenRouter lists paid models too; only the `:free` ones cost nothing.
    let free_only = is_openrouter(base_url);
    let keep_all = is_local(base_url);
    Ok(data
        .iter()
        .filter_map(|model| model.get(id_field).and_then(Value::as_str))
        .filter(|model_id| keep_all || (is_coding_model(model_id) && (!free_only || model_id.ends_with(":free"))))
        .map(String::from)
        .collect())
}

/// Save keys, one provider each. Returns (provider id, models found) per key, or the error for that key.
pub fn add(service_id: &str, base_url: &str, keys: &[String], account: &str) -> Result<Vec<(String, Result<usize>)>> {
    let base_url = crate::kaggle::clean_base_url(base_url)?;
    let service_id: String = service_id.trim().to_lowercase().chars().filter(|character| character.is_ascii_alphanumeric() || *character == '-').collect();
    if service_id.is_empty() || NOT_API_KEYS.contains(&service_id.as_str()) {
        bail!("pick a service name");
    }
    let mut config = read_config()?;
    let mut results = Vec::new();
    let mut saved_ids = Vec::new();
    for api_key in keys.iter().map(|key| key.trim()).filter(|key| !key.is_empty()) {
        // Some services list models without a key, so a short chat proves the key works.
        let models = match coding_models(&base_url, api_key) {
            Ok(models) if models.is_empty() => Err(anyhow::anyhow!("no coding models offered for this key")),
            Ok(models) => chat_once(&base_url, api_key, quick_model(&models)).map(|_| models),
            other => other,
        };
        let models = match models {
            Ok(models) => models,
            Err(error) => {
                results.push((key_hint(api_key), Err(error)));
                continue;
            }
        };
        let providers = config.as_object_mut().context("opencode.json is not an object")?.entry("provider").or_insert_with(|| json!({}));
        let providers = providers.as_object_mut().context("provider is not an object")?;
        let provider_id = free_provider_id(&service_id, providers);
        providers.insert(
            provider_id.clone(),
            json!({ "npm": "@ai-sdk/openai-compatible", "name": provider_title(&provider_id), "options": { "baseURL": base_url, "apiKey": api_key }, "models": model_entries(&models) }),
        );
        saved_ids.push(provider_id.clone());
        results.push((provider_id, Ok(models.len())));
    }
    if !saved_ids.is_empty() {
        write_config(&config)?;
        let mut accounts = read_accounts();
        for provider_id in saved_ids {
            if account.trim().is_empty() {
                accounts.remove(&provider_id);
            } else {
                accounts.insert(provider_id, json!(account.trim()));
            }
        }
        write_accounts(&accounts)?;
    }
    Ok(results)
}

pub fn remove(provider_id: &str) -> Result<()> {
    let mut config = read_config()?;
    let providers = config.get_mut("provider").and_then(Value::as_object_mut).context("no providers in opencode.json")?;
    let is_key = providers.get(provider_id).is_some_and(|provider| is_api_key_provider(provider_id, provider));
    if !is_key {
        bail!("no API key provider '{provider_id}'");
    }
    providers.remove(provider_id);
    write_config(&config)?;
    let mut accounts = read_accounts();
    if accounts.remove(provider_id).is_some() {
        write_accounts(&accounts)?;
    }
    Ok(())
}

/// Minutes until 00:00 UTC, when Cloudflare's free neurons come back.
pub fn minutes_to_daily_reset() -> i64 {
    use chrono::Timelike as _;
    let now = chrono::Utc::now();
    24 * 60 - i64::from(now.hour() * 60 + now.minute())
}

/// Today's free allowance of one key: how much is used of how much, and in what ("neurons", "requests").
pub struct DailyUsage {
    pub used: f64,
    pub limit: f64,
    pub unit: &'static str,
}

/// Today's free use for Cloudflare and OpenRouter keys (both reset at 00:00 UTC). None for other services.
pub fn daily_usage(provider_id: &str) -> Result<Option<DailyUsage>> {
    let config = read_config()?;
    let provider = config.get("provider").and_then(|providers| providers.get(provider_id)).context("no such provider")?;
    let base_url = provider.pointer("/options/baseURL").and_then(Value::as_str).unwrap_or_default();
    let api_key = provider.pointer("/options/apiKey").and_then(Value::as_str).unwrap_or_default();
    if is_openrouter(base_url) {
        return openrouter_requests_today(api_key).map(Some);
    }
    let Some(account_id) = base_url.split("/accounts/").nth(1).and_then(|rest| rest.split('/').next()).filter(|_| base_url.contains("api.cloudflare.com")) else {
        return Ok(None);
    };
    let used = cloudflare_neurons_today(account_id, api_key)?;
    Ok(Some(DailyUsage { used, limit: CLOUDFLARE_DAILY_NEURONS, unit: "neurons" }))
}

fn is_local(base_url: &str) -> bool {
    let host = base_url.split("://").nth(1).unwrap_or_default();
    ["127.0.0.1", "localhost", "[::1]"].iter().any(|local_host| host.starts_with(local_host))
}

fn is_openrouter(base_url: &str) -> bool {
    base_url.contains("openrouter.ai")
}

/// OpenRouter counts free-model requests per key: 50 a day, or 1,000 once $10 was ever bought.
fn openrouter_requests_today(api_key: &str) -> Result<DailyUsage> {
    let reply = http_json("https://openrouter.ai/api/v1/key", api_key, None)?;
    let counter = reply.pointer("/data/free_model_daily_requests").context("OpenRouter sent no free-request counter")?;
    let number = |name: &str| counter.get(name).and_then(Value::as_f64).unwrap_or(0.0);
    Ok(DailyUsage { used: number("used"), limit: number("limit"), unit: "requests" })
}

/// Neurons a Cloudflare account used today (UTC). Needs the token's "Account Analytics: Read" permission.
fn cloudflare_neurons_today(account_id: &str, api_key: &str) -> Result<f64> {
    let today = chrono::Utc::now().format("%Y-%m-%d").to_string();
    let query = "query($account:String!,$start:Time!,$end:Time!){viewer{accounts(filter:{accountTag:$account}){aiInferenceAdaptiveGroups(limit:100,filter:{datetime_geq:$start,datetime_leq:$end}){sum{totalNeurons}}}}}";
    let body = json!({ "query": query, "variables": { "account": account_id, "start": format!("{today}T00:00:00Z"), "end": format!("{today}T23:59:59Z") } });
    let reply = http_json("https://api.cloudflare.com/client/v4/graphql", api_key, Some(&body))?;
    if let Some(error) = reply.pointer("/errors/0/message").and_then(Value::as_str) {
        if error.contains("not authorized") {
            bail!("usage needs the token's Account Analytics: Read permission");
        }
        bail!("usage: {error}");
    }
    let groups = reply.pointer("/data/viewer/accounts/0/aiInferenceAdaptiveGroups").and_then(Value::as_array).context("Cloudflare sent no usage")?;
    Ok(groups.iter().filter_map(|group| group.pointer("/sum/totalNeurons").and_then(Value::as_f64)).sum())
}

/// The model most likely to answer fast: a small "lightning", "flash" or "mini" one, else the first.
fn quick_model(models: &[String]) -> &str {
    let quick = |word: &str| models.iter().find(|model_id| model_id.to_lowercase().contains(word));
    quick("lightning").or_else(|| quick("flash")).or_else(|| quick("mini")).or(models.first()).map_or("", String::as_str)
}

fn chat_once(base_url: &str, api_key: &str, model_id: &str) -> Result<f64> {
    let started = std::time::Instant::now();
    let body = json!({ "model": model_id, "max_tokens": 1, "messages": [{ "role": "user", "content": "hi" }] });
    http_json(&format!("{base_url}/chat/completions"), api_key, Some(&body))?;
    Ok(started.elapsed().as_secs_f64())
}

/// A one-token chat with the provider's quickest model. Ok(seconds) or the error.
pub fn test(provider_id: &str) -> Result<f64> {
    let config = read_config()?;
    let provider = config.get("provider").and_then(|providers| providers.get(provider_id)).context("no such provider")?;
    let base_url = provider.pointer("/options/baseURL").and_then(Value::as_str).unwrap_or_default();
    let api_key = provider.pointer("/options/apiKey").and_then(Value::as_str).unwrap_or_default();
    let models: Vec<String> = provider.get("models").and_then(Value::as_object).map(|models| models.keys().cloned().collect()).unwrap_or_default();
    if models.is_empty() {
        bail!("no models saved");
    }
    chat_once(base_url, api_key, quick_model(&models))
}

fn chat_reply(base_url: &str, api_key: &str, model_id: &str, prompt: &str, max_tokens: u32) -> Result<String> {
    let body = json!({ "model": model_id, "max_tokens": max_tokens, "messages": [{ "role": "user", "content": prompt }] });
    let reply = http_json(&format!("{base_url}/chat/completions"), api_key, Some(&body))?;
    let text = reply.pointer("/choices/0/message/content").and_then(Value::as_str).unwrap_or_default().trim().to_string();
    if text.is_empty() {
        bail!("the model sent an empty answer");
    }
    Ok(text)
}

/// One question to the first saved API-key provider that answers. Blocking: run it off the UI thread.
pub fn ask(prompt: &str, max_tokens: u32) -> Result<String> {
    ask_preferring(prompt, max_tokens, &[])
}

/// Like `ask`, but tries first the providers whose id contains one of `prefer`, in that order.
pub fn ask_preferring(prompt: &str, max_tokens: u32, prefer: &[&str]) -> Result<String> {
    let config = read_config()?;
    let providers = config.get("provider").and_then(Value::as_object).context("no API key saved: add one in Settings")?;
    let rank = |provider_id: &str| prefer.iter().position(|word| provider_id.to_lowercase().contains(word)).unwrap_or(prefer.len());
    let mut ordered: Vec<(&String, &Value)> = providers.iter().filter(|(provider_id, provider)| is_api_key_provider(provider_id, provider)).collect();
    ordered.sort_by_key(|(provider_id, _)| rank(provider_id));
    let mut last_error = None;
    for (provider_id, provider) in ordered {
        let base_url = provider.pointer("/options/baseURL").and_then(Value::as_str).unwrap_or_default();
        let api_key = provider.pointer("/options/apiKey").and_then(Value::as_str).unwrap_or_default();
        let models: Vec<String> = provider.get("models").and_then(Value::as_object).map(|models| models.keys().cloned().collect()).unwrap_or_default();
        if models.is_empty() {
            continue;
        }
        match chat_reply(base_url, api_key, quick_model(&models), prompt, max_tokens) {
            Ok(text) => return Ok(text),
            Err(error) => last_error = Some(format!("{provider_id}: {error}")),
        }
    }
    bail!("{}", last_error.unwrap_or_else(|| "no API key with models saved: add one in Settings".to_string()))
}

/// JSON over curl.exe. The key goes in a header file, the body in a file; neither on the command line.
fn http_json(url: &str, api_key: &str, body: Option<&Value>) -> Result<Value> {
    let folder = std::env::temp_dir();
    let unique = format!("{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |time| time.as_nanos()));
    let header_file = folder.join(format!("mirai-key-{unique}.txt"));
    let body_file = folder.join(format!("mirai-body-{unique}.json"));
    std::fs::write(&header_file, format!("Authorization: Bearer {api_key}\nContent-Type: application/json\n"))?;
    let mut command = std::process::Command::new("curl.exe");
    command.args(["-s", "--max-time", "60", "-w", "\n%{http_code}", "-H"]).arg(format!("@{}", header_file.display()));
    if let Some(body) = body {
        std::fs::write(&body_file, body.to_string())?;
        command.arg("--data-binary").arg(format!("@{}", body_file.display()));
    }
    command.arg(url);
    crate::orchestration::hide_window(&mut command);
    let output = command.output();
    let _ = std::fs::remove_file(&header_file);
    let _ = std::fs::remove_file(&body_file);
    let text = String::from_utf8_lossy(&output.context("curl.exe did not run")?.stdout).to_string();
    let (reply, code) = text.rsplit_once('\n').unwrap_or(("", text.as_str()));
    match code.trim() {
        "200" => serde_json::from_str(reply).context("the service did not answer with JSON"),
        "000" => bail!("no answer within 60 s"),
        "401" | "403" => bail!("key rejected ({})", code.trim()),
        other => bail!("HTTP {other}: {}", reply.chars().take(160).collect::<String>()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hint_hides_the_key() {
        assert_eq!(key_hint("nvapi-abcdefghijklmnop1234"), "nvapi-…1234");
        assert_eq!(key_hint("short"), "…");
    }

    #[test]
    fn keeps_only_coding_models() {
        assert!(is_coding_model("z-ai/glm-5.3-flash"));
        assert!(is_coding_model("nvidia/nemotron-3.5-lightning-30b-a3b"));
        assert!(!is_coding_model("nvidia/nemotron-3.5-embed-1b"));
        assert!(!is_coding_model("qwen/qwen-image"));
        assert!(!is_coding_model("anthropic-claude-sonnet-5.5"));
    }

    #[test]
    fn second_key_gets_a_number() {
        let providers: serde_json::Map<String, Value> = [("nvidia".to_string(), json!({}))].into_iter().collect();
        assert_eq!(free_provider_id("nvidia", &providers), "nvidia-2");
        assert_eq!(free_provider_id("do", &providers), "do");
    }
}
