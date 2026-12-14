use super::*;

pub const MIRAI_AGENT_ID_PREFIX: &str = "mirai-agent-";

pub fn mirai_agent_id(provider_id: &str) -> String {
    format!("{MIRAI_AGENT_ID_PREFIX}{provider_id}")
}

fn has_api_key(provider: &Value) -> bool {
    provider.pointer("/options/apiKey").and_then(Value::as_str).is_some_and(|key| !key.is_empty())
}

fn first_model(provider: &Value) -> Option<String> {
    provider.get("models").and_then(Value::as_object).and_then(|models| models.keys().next().cloned())
}

/// Default off: only `"miraiAgent": {"<provider id>": {"enabled": true}}` switches a provider on.
pub fn mirai_agent_enabled_in(settings: &Value, provider_id: &str) -> bool {
    settings.pointer(&format!("/miraiAgent/{provider_id}/enabled")).and_then(Value::as_bool) == Some(true)
}

pub fn mirai_agent_enabled(provider_id: &str) -> bool {
    let Ok(text) = std::fs::read_to_string(settings_path()) else { return false };
    serde_json::from_str::<Value>(&text).is_ok_and(|settings| mirai_agent_enabled_in(&settings, provider_id))
}

/// One spec per enabled provider id (one key each) that has an API key in opencode.json.
pub fn mirai_agent_specs_from(settings: &Value, opencode: &Value, program: &str) -> Vec<AgentSpec> {
    let Some(entries) = settings.get("miraiAgent").and_then(Value::as_object) else { return Vec::new() };
    let Some(providers) = opencode.get("provider").and_then(Value::as_object) else { return Vec::new() };
    let mut specs: Vec<AgentSpec> = entries
        .keys()
        .filter(|provider_id| mirai_agent_enabled_in(settings, provider_id))
        .filter(|provider_id| providers.get(provider_id.as_str()).is_some_and(has_api_key))
        .map(|provider_id| {
            let chosen = settings.pointer(&format!("/miraiAgent/{provider_id}/model")).and_then(Value::as_str).filter(|model| !model.is_empty());
            let model = chosen.map(String::from).or_else(|| providers.get(provider_id).and_then(first_model));
            build_spec(provider_id, model, program)
        })
        .collect();
    specs.sort_by(|left, right| left.id.cmp(&right.id));
    specs
}

fn build_spec(provider_id: &str, model: Option<String>, program: &str) -> AgentSpec {
    let label = crate::api_keys::provider_title(provider_id);
    let mut environment = vec![("MIRAI_AGENT_PROVIDER".to_string(), provider_id.to_string()), ("MIRAI_AGENT_LABEL".to_string(), label.clone())];
    environment.extend(model.clone().map(|model| ("MIRAI_AGENT_MODEL".to_string(), model)));
    AgentSpec {
        id: mirai_agent_id(provider_id),
        provider: "mirai-agent".into(),
        display_name: format!("{label} · Mirai agent"),
        command: program.to_string(),
        args: vec!["agent-acp".into()],
        environment,
        windows_user: None,
        protocol: Protocol::Acp,
        default_model: model,
        limit: None,
        terminal_only: false,
        cline_thinking: None,
        cline_compaction: None,
        cline_auto_approve: None,
        cline_binary_path: None,
    }
}

pub(super) fn mirai_agent_specs() -> Vec<AgentSpec> {
    let Ok(program) = std::env::current_exe() else { return Vec::new() };
    let Ok(settings_text) = std::fs::read_to_string(settings_path()) else { return Vec::new() };
    let Ok(opencode_text) = std::fs::read_to_string(crate::kaggle::config_path()) else { return Vec::new() };
    let (Ok(settings), Ok(opencode)) = (serde_json::from_str::<Value>(&settings_text), serde_json::from_str::<Value>(&opencode_text)) else { return Vec::new() };
    mirai_agent_specs_from(&settings, &opencode, &program.to_string_lossy())
}

/// Switches Mirai agent on or off for one provider id and remembers the model, keeping every other key.
pub fn set_mirai_agent(provider_id: &str, enabled: bool, model: Option<&str>) -> Result<()> {
    let path = settings_path();
    let text = std::fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
    let mut settings: Value = serde_json::from_str(&text).context("parse agents.json")?;
    write_mirai_agent_flag(&mut settings, provider_id, enabled, model)?;
    let temporary = path.with_extension("json.tmp");
    std::fs::write(&temporary, serde_json::to_string_pretty(&settings)?)?;
    std::fs::rename(&temporary, &path)?;
    Ok(())
}

fn write_mirai_agent_flag(settings: &mut Value, provider_id: &str, enabled: bool, model: Option<&str>) -> Result<()> {
    let root = settings.as_object_mut().context("agents.json is not an object")?;
    let section = root.entry("miraiAgent").or_insert_with(|| serde_json::json!({}));
    let entries = section.as_object_mut().context("miraiAgent is not an object")?;
    let entry = entries.entry(provider_id).or_insert_with(|| serde_json::json!({}));
    let fields = entry.as_object_mut().context("miraiAgent entry is not an object")?;
    fields.insert("enabled".into(), Value::Bool(enabled));
    if let Some(model) = model.filter(|model| !model.is_empty()) {
        fields.insert("model".into(), Value::String(model.to_string()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn opencode() -> Value {
        json!({ "provider": {
            "nvidia": { "options": { "apiKey": "k1" }, "models": { "m1": {}, "m2": {} } },
            "nvidia-2": { "options": { "apiKey": "k2" }, "models": { "m1": {} } },
            "other": { "options": { "apiKey": "k3" }, "models": { "x": {} } },
            "nokey": { "options": {}, "models": { "y": {} } }
        }})
    }

    #[::core::prelude::v1::test]
    fn off_by_default() {
        assert!(mirai_agent_specs_from(&json!({}), &opencode(), "mirai.exe").is_empty());
        assert!(!mirai_agent_enabled_in(&json!({ "miraiAgent": { "nvidia": {} } }), "nvidia"));
    }

    #[::core::prelude::v1::test]
    fn one_spec_per_enabled_key() {
        let settings = json!({ "miraiAgent": {
            "nvidia": { "enabled": true, "model": "m2" },
            "nvidia-2": { "enabled": true },
            "other": { "enabled": false },
            "nokey": { "enabled": true },
            "gone": { "enabled": true }
        }});
        let specs = mirai_agent_specs_from(&settings, &opencode(), "mirai.exe");
        assert_eq!(specs.len(), 2);
        assert_eq!(specs[1].id, "mirai-agent-nvidia-2");
        assert_eq!(specs[1].display_name, "NVIDIA 2 · Mirai agent");
        assert!(specs[1].environment.contains(&("MIRAI_AGENT_PROVIDER".into(), "nvidia-2".into())));
        let spec = &specs[0];
        assert_eq!(spec.id, "mirai-agent-nvidia");
        assert_eq!(spec.display_name, "NVIDIA · Mirai agent");
        assert_eq!(spec.args, ["agent-acp"]);
        assert_eq!(spec.command, "mirai.exe");
        assert!(spec.environment.contains(&("MIRAI_AGENT_PROVIDER".into(), "nvidia".into())));
        assert!(spec.environment.contains(&("MIRAI_AGENT_MODEL".into(), "m2".into())));
    }

    #[::core::prelude::v1::test]
    fn model_falls_back_to_first_model() {
        let settings = json!({ "miraiAgent": { "other": { "enabled": true } } });
        let specs = mirai_agent_specs_from(&settings, &opencode(), "mirai.exe");
        assert!(specs[0].environment.contains(&("MIRAI_AGENT_MODEL".into(), "x".into())));
    }

    #[::core::prelude::v1::test]
    fn setting_the_flag_keeps_other_keys() {
        let mut settings = json!({ "providerInstances": {}, "other": 1 });
        write_mirai_agent_flag(&mut settings, "nvidia", true, Some("m1")).unwrap();
        assert!(mirai_agent_enabled_in(&settings, "nvidia"));
        assert_eq!(settings["miraiAgent"]["nvidia"]["model"], "m1");
        assert_eq!(settings["other"], 1);
        write_mirai_agent_flag(&mut settings, "nvidia", false, None).unwrap();
        assert!(!mirai_agent_enabled_in(&settings, "nvidia"));
        assert_eq!(settings["miraiAgent"]["nvidia"]["model"], "m1");
    }
}
