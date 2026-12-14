use super::anchor::is_fully_anchored;
use super::compile::{CompiledRule, compile_rule};
use super::schema::RuleFile;
use std::sync::LazyLock;

pub const BUILTIN_RULES_TOML: &str = include_str!(concat!(env!("OUT_DIR"), "/builtin_filters.toml"));

static BUILTIN_RULES: LazyLock<Vec<CompiledRule>> =
    LazyLock::new(|| load_rules(BUILTIN_RULES_TOML).unwrap_or_default());

pub fn load_rules(toml_text: &str) -> Result<Vec<CompiledRule>, String> {
    let file: RuleFile = toml::from_str(toml_text).map_err(|problem| problem.to_string())?;
    if file.schema_version != 1 {
        return Err(format!("unsupported schema_version {}", file.schema_version));
    }
    let mut rules = Vec::new();
    for (name, definition) in file.filters {
        if !is_fully_anchored(&definition.match_command) {
            continue;
        }
        if let Ok(rule) = compile_rule(name, definition) {
            rules.push(rule);
        }
    }
    Ok(rules)
}

pub fn find_builtin_rule(command: &str) -> Option<&'static CompiledRule> {
    BUILTIN_RULES.iter().find(|rule| rule.matches(command))
}

pub fn builtin_rule_count() -> usize {
    BUILTIN_RULES.len()
}
