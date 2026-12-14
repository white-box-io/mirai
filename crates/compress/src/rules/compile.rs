use super::schema::RuleDefinition;
use regex::{Regex, RegexSet};

pub struct ReplaceStep {
    pub pattern: Regex,
    pub replacement: String,
}

pub struct MatchOutputStep {
    pub pattern: Regex,
    pub message: String,
    pub unless: Option<Regex>,
}

pub enum LineFilter {
    None,
    Strip(RegexSet),
    Keep(RegexSet),
}

pub struct CompiledRule {
    pub name: String,
    pub match_command: Regex,
    pub exclude_command: Option<Regex>,
    pub strip_ansi: bool,
    pub replace: Vec<ReplaceStep>,
    pub match_output: Vec<MatchOutputStep>,
    pub line_filter: LineFilter,
    pub truncate_lines_at: Option<usize>,
    pub head_lines: Option<usize>,
    pub tail_lines: Option<usize>,
    pub max_lines: Option<usize>,
    pub on_empty: Option<String>,
}

impl CompiledRule {
    pub fn matches(&self, command: &str) -> bool {
        self.match_command.is_match(command)
            && !self.exclude_command.as_ref().is_some_and(|exclude| exclude.is_match(command))
    }
}

pub fn compile_rule(name: String, definition: RuleDefinition) -> Result<CompiledRule, String> {
    if !definition.strip_lines_matching.is_empty() && !definition.keep_lines_matching.is_empty() {
        return Err("strip_lines_matching and keep_lines_matching are mutually exclusive".into());
    }
    Ok(CompiledRule {
        name,
        match_command: compile_regex(&definition.match_command, "match_command")?,
        exclude_command: compile_optional(definition.exclude_command.as_deref(), "exclude_command")?,
        strip_ansi: definition.strip_ansi,
        replace: compile_replace_steps(definition.replace)?,
        match_output: compile_match_output_steps(definition.match_output)?,
        line_filter: compile_line_filter(&definition.strip_lines_matching, &definition.keep_lines_matching)?,
        truncate_lines_at: definition.truncate_lines_at,
        head_lines: definition.head_lines,
        tail_lines: definition.tail_lines,
        max_lines: definition.max_lines,
        on_empty: definition.on_empty,
    })
}

fn compile_regex(pattern: &str, label: &str) -> Result<Regex, String> {
    Regex::new(pattern).map_err(|problem| format!("invalid {label} '{pattern}': {problem}"))
}

fn compile_optional(pattern: Option<&str>, label: &str) -> Result<Option<Regex>, String> {
    pattern.map(|text| compile_regex(text, label)).transpose()
}

fn compile_replace_steps(
    rules: Vec<super::schema::ReplaceRule>,
) -> Result<Vec<ReplaceStep>, String> {
    rules
        .into_iter()
        .map(|rule| {
            Ok(ReplaceStep {
                pattern: compile_regex(&rule.pattern, "replace pattern")?,
                replacement: rule.replacement,
            })
        })
        .collect()
}

fn compile_match_output_steps(
    rules: Vec<super::schema::MatchOutputRule>,
) -> Result<Vec<MatchOutputStep>, String> {
    rules
        .into_iter()
        .map(|rule| {
            Ok(MatchOutputStep {
                pattern: compile_regex(&rule.pattern, "match_output pattern")?,
                unless: compile_optional(rule.unless.as_deref(), "match_output unless")?,
                message: rule.message,
            })
        })
        .collect()
}

fn compile_line_filter(strip: &[String], keep: &[String]) -> Result<LineFilter, String> {
    if !strip.is_empty() {
        return Ok(LineFilter::Strip(compile_set(strip, "strip_lines_matching")?));
    }
    if !keep.is_empty() {
        return Ok(LineFilter::Keep(compile_set(keep, "keep_lines_matching")?));
    }
    Ok(LineFilter::None)
}

fn compile_set(patterns: &[String], label: &str) -> Result<RegexSet, String> {
    RegexSet::new(patterns).map_err(|problem| format!("invalid {label}: {problem}"))
}
