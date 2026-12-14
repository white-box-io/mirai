use std::path::PathBuf;

use serde_json::Value;

use crate::provider::rate_limit::limit_for;
use crate::provider::{ProviderConfig, openrouter};

pub const DEFAULT_CONTEXT_WINDOW: u32 = 128_000;

#[derive(Debug, Clone)]
pub struct ProviderChoice {
    pub label: String,
    pub configs: Vec<ProviderConfig>,
    pub models: Vec<String>,
    pub model: String,
    pub context_window: u32,
    pub provider_id: String,
    pub request_limit: Option<u32>,
}

impl ProviderChoice {
    pub fn set_model(&mut self, model: &str) {
        self.model = model.to_string();
        self.configs.iter_mut().for_each(|config| config.model = model.to_string());
    }
}

pub fn config_path() -> PathBuf {
    let home = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")).unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join(".config").join("opencode").join("opencode.json")
}

pub fn load_choice(provider_id: &str, model_hint: Option<&str>) -> Result<ProviderChoice, String> {
    let text = std::fs::read_to_string(config_path()).map_err(|error| format!("cannot read opencode.json: {error}"))?;
    let config: Value = serde_json::from_str(&text).map_err(|error| format!("opencode.json is not valid JSON: {error}"))?;
    choice_from_config(&config, provider_id, model_hint)
}

pub fn choice_from_config(config: &Value, provider_id: &str, model_hint: Option<&str>) -> Result<ProviderChoice, String> {
    let providers = config.get("provider").and_then(Value::as_object).ok_or("opencode.json has no providers")?;
    let main = providers.get(provider_id).ok_or_else(|| format!("no API key provider '{provider_id}'"))?;
    let models = model_ids(main);
    let model = pick_model(provider_id, model_hint, &models)?;
    let config = provider_config(main, &model).ok_or_else(|| format!("provider '{provider_id}' has no API key"))?;
    let context_window = context_window_of(main, &model);
    let request_limit = limit_for(provider_id, main);
    let label = provider_id.to_string();
    Ok(ProviderChoice { label, configs: vec![config], models, model, context_window, provider_id: provider_id.to_string(), request_limit })
}

fn model_ids(provider: &Value) -> Vec<String> {
    provider.get("models").and_then(Value::as_object).map(|models| models.keys().cloned().collect()).unwrap_or_default()
}

fn pick_model(provider_id: &str, model_hint: Option<&str>, models: &[String]) -> Result<String, String> {
    let prefix = format!("{provider_id}/");
    let hinted = model_hint.map(|hint| hint.strip_prefix(&prefix).unwrap_or(hint)).filter(|hint| !hint.is_empty());
    match hinted {
        Some(model) => Ok(model.to_string()),
        None => models.first().cloned().ok_or_else(|| format!("provider '{provider_id}' lists no models")),
    }
}

fn provider_config(provider: &Value, model: &str) -> Option<ProviderConfig> {
    let api_key = provider.pointer("/options/apiKey").and_then(Value::as_str).filter(|key| !key.is_empty())?;
    let base_url = provider.pointer("/options/baseURL").and_then(Value::as_str).unwrap_or_default();
    if base_url.contains("openrouter.ai") {
        return Some(openrouter(api_key, model));
    }
    Some(ProviderConfig {
        base_url: base_url.trim_end_matches('/').to_string(),
        api_key: api_key.to_string(),
        model: model.to_string(),
        extra_headers: Vec::new(),
    })
}

fn context_window_of(provider: &Value, model: &str) -> u32 {
    provider
        .get("models")
        .and_then(|models| models.get(model))
        .and_then(|entry| entry.pointer("/limit/context"))
        .and_then(Value::as_u64)
        .map_or(DEFAULT_CONTEXT_WINDOW, |window| window.min(u64::from(u32::MAX)) as u32)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn sample() -> Value {
        json!({ "provider": {
            "nvidia": { "options": { "apiKey": "k1", "baseURL": "https://a/v1/" }, "models": { "m1": { "limit": { "context": 64000 } }, "m2": {} } },
            "nvidia-2": { "options": { "apiKey": "k2", "baseURL": "https://a/v1" }, "models": { "m1": {} } },
            "other": { "options": { "apiKey": "k3", "baseURL": "https://b/v1" }, "models": { "x": {} } }
        }})
    }

    #[::core::prelude::v1::test]
    fn only_the_given_key_is_used() {
        let choice = choice_from_config(&sample(), "nvidia", Some("nvidia/m1")).unwrap();
        let keys: Vec<&str> = choice.configs.iter().map(|config| config.api_key.as_str()).collect();
        assert_eq!(keys, ["k1"]);
        let second = choice_from_config(&sample(), "nvidia-2", None).unwrap();
        assert_eq!(second.configs[0].api_key, "k2");
        assert_eq!(choice.model, "m1");
        assert_eq!(choice.context_window, 64000);
        assert_eq!(choice.configs[0].base_url, "https://a/v1");
    }

    #[::core::prelude::v1::test]
    fn missing_model_hint_uses_first_model_and_default_window() {
        let choice = choice_from_config(&sample(), "other", None).unwrap();
        assert_eq!(choice.model, "x");
        assert_eq!(choice.context_window, DEFAULT_CONTEXT_WINDOW);
    }

    #[::core::prelude::v1::test]
    fn unknown_provider_is_an_error() {
        assert!(choice_from_config(&sample(), "nope", None).is_err());
    }
}
