pub(crate) fn today() -> String {
    agent::settings::now_iso_utc().chars().take(10).collect()
}

/// `F:\work\app\src\a.php` inside `F:\work\app` → `src\a.php`.
pub(crate) fn is_antigravity(spec: &agent::settings::AgentSpec) -> bool {
    let provider = spec.provider.to_lowercase();
    provider == "agy" || provider.contains("antigravity") || spec.id.starts_with("antigravity")
}

pub fn relative_path(path: &str, project_folder: &str) -> String {
    let normalized_path = path.replace('/', "\\");
    let folder = project_folder.replace('/', "\\");
    let folder = folder.trim_end_matches('\\');
    match normalized_path.get(..folder.len()) {
        Some(start) if start.eq_ignore_ascii_case(folder) && normalized_path[folder.len()..].starts_with('\\') => {
            normalized_path[folder.len() + 1..].to_string()
        }
        _ => path.to_string(),
    }
}

/// The offered model id for a wanted name: exact id first, then an id or label containing it ("haiku" → "claude-haiku-4-5").
pub(super) fn offered_model(wanted: &str, models: &[(String, String)]) -> Option<String> {
    let wanted_lower = wanted.to_lowercase();
    models
        .iter()
        .find(|(id, _)| id == wanted)
        .or_else(|| models.iter().find(|(id, name)| id.to_lowercase().contains(&wanted_lower) || name.to_lowercase().contains(&wanted_lower)))
        .map(|(id, _)| id.clone())
}
