//! Your saved team templates ("Save as template" in New team): one file each in `~/.mirai/teams/templates/`.

use std::path::PathBuf;

use team::{TeamTemplate, built_in_templates, template_file_stem};

fn templates_dir() -> PathBuf {
    paths::mirai_dir().join("teams").join("templates")
}

/// Built-in templates first, then yours by name.
pub fn team_templates() -> Vec<TeamTemplate> {
    let mut saved: Vec<TeamTemplate> = std::fs::read_dir(templates_dir())
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| path.extension().is_some_and(|extension| extension == "json"))
                .filter_map(|path| std::fs::read_to_string(path).ok())
                .filter_map(|text| serde_json::from_str::<TeamTemplate>(&text).ok())
                .map(|template| TeamTemplate { built_in: false, ..template })
                .collect()
        })
        .unwrap_or_default();
    saved.sort_by(|left, right| left.name.to_lowercase().cmp(&right.name.to_lowercase()));
    let mut all = built_in_templates();
    all.extend(saved);
    all
}

/// Saves (or replaces) a template by its name.
pub fn save_team_template(template: &TeamTemplate) -> Result<(), String> {
    if template.name.trim().is_empty() {
        return Err("a template needs a name".into());
    }
    let template = TeamTemplate { built_in: false, ..template.clone() };
    let bytes = serde_json::to_vec_pretty(&template).map_err(|error| error.to_string())?;
    let path = templates_dir().join(format!("{}.json", template_file_stem(&template.name)));
    std::fs::create_dir_all(templates_dir()).map_err(|error| error.to_string())?;
    paths::safe_file::atomic_write(&path, &bytes).map_err(|error| error.to_string())
}
