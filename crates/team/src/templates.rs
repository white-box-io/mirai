//! Team templates for "New team": five built in (decisions.md, 2026-12-20) plus Blank, and your saved ones.

use serde::{Deserialize, Serialize};

/// One helper in a template: the @name, its role, and optionally the account and model picked for it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TemplateRole {
    pub name: String,
    pub role: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TeamTemplate {
    pub name: String,
    /// The leader's account and model; None = the best free account.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub leader_agent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub leader_model: Option<String>,
    /// Helpers, leader not included.
    pub helpers: Vec<TemplateRole>,
    #[serde(default)]
    pub built_in: bool,
}

fn role(name: &str, role: &str) -> TemplateRole {
    TemplateRole { name: name.into(), role: role.into(), agent_id: None, model: None }
}

fn built_in(name: &str, helpers: Vec<TemplateRole>) -> TeamTemplate {
    TeamTemplate { name: name.into(), leader_agent: None, leader_model: None, helpers, built_in: true }
}

pub const BLANK: &str = "Blank";

/// The five built-in templates, in the order "Start from" shows them. Blank is not one of them.
pub fn built_in_templates() -> Vec<TeamTemplate> {
    vec![
        built_in("Web development", vec![role("API", "Backend"), role("UI", "Frontend"), role("DB", "Database"), role("Tester", "Tests")]),
        built_in("Bug hunt", vec![role("Repro", "Reproducer"), role("Logs", "Log reader"), role("Fixer", "Fixer"), role("Tester", "Tests")]),
        built_in("Security & review", vec![role("Auditor", "Code auditor"), role("Auth", "Auth checker"), role("Deps", "Dependency scanner"), role("Reviewer", "Reviewer")]),
        built_in("UI/UX experts", vec![role("UX", "UX researcher"), role("Designer", "UI designer"), role("A11y", "Accessibility"), role("UI", "Frontend")]),
        built_in("Release & docs", vec![role("CI", "Build/CI"), role("Deploy", "Deploy"), role("Reader", "Code reader"), role("Writer", "Writer")]),
    ]
}

/// A file name for a saved template: letters, digits, '-' and '_' only.
pub fn template_file_stem(name: &str) -> String {
    let stem: String = name.trim().chars().map(|ch| if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' { ch.to_ascii_lowercase() } else { '-' }).collect();
    let stem = stem.trim_matches('-').to_string();
    if stem.is_empty() { "template".into() } else { stem }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn five_templates_with_four_helpers_each() {
        let templates = built_in_templates();
        assert_eq!(templates.len(), 5);
        assert!(templates.iter().all(|template| template.helpers.len() == 4 && template.built_in));
    }

    #[test]
    fn file_stems_are_safe() {
        assert_eq!(template_file_stem("Security & review"), "security---review");
        assert_eq!(template_file_stem("  "), "template");
    }
}
