use super::*;

/// Only when Codex does not say which levels its model takes.
pub const CODEX_EFFORTS: [&str; 3] = ["low", "medium", "high"];

pub(super) fn codex_model_entries(listed: &Value) -> Vec<Value> {
    listed.get("data").and_then(Value::as_array).cloned().unwrap_or_default()
}

pub(super) fn codex_model_id(model: &Value) -> Option<String> {
    Some(model.get("model").or_else(|| model.get("id")).or_else(|| model.get("slug"))?.as_str()?.to_string())
}

/// (id, name) of each model Codex's `model/list` shows.
pub(super) fn codex_models(listed: &Value) -> Vec<(String, String)> {
    codex_model_entries(listed)
        .iter()
        .filter(|model| model.get("hidden").and_then(Value::as_bool) != Some(true))
        .filter_map(|model| {
            let id = codex_model_id(model)?;
            let name = model.get("displayName").and_then(Value::as_str).unwrap_or(&id).to_string();
            Some((id, name))
        })
        .collect()
}

/// The reasoning levels one model takes, from `model/list` (camelCase or snake_case, strings or objects).
pub(super) fn codex_efforts(listed: &Value, model_id: &str) -> Option<Vec<String>> {
    let model = codex_model_entries(listed).into_iter().find(|model| codex_model_id(model).as_deref() == Some(model_id))?;
    let levels = model.get("supportedReasoningEfforts").or_else(|| model.get("supported_reasoning_levels"))?.as_array()?.clone();
    let efforts: Vec<String> = levels
        .iter()
        .filter_map(|level| level.as_str().or_else(|| level.get("reasoningEffort").or_else(|| level.get("effort"))?.as_str()).map(String::from))
        .collect();
    (!efforts.is_empty()).then_some(efforts)
}
