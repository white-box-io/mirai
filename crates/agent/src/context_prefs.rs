//! Settings for the token-saving features (Settings → Models and defaults → Context).

use crate::store::{load_preferences, save_preferences};

pub const DEFAULT_REPO_MAP_BUDGET: u32 = 1500;
pub const MIN_REPO_MAP_BUDGET: u32 = 500;
pub const MAX_REPO_MAP_BUDGET: u32 = 4000;
pub const DEFAULT_TOOL_OUTPUT_TOKENS: u32 = 2000;

/// Off by default: the overview cost about 1,500 tokens on every new thread, and agents can ask for it.
pub fn repo_map_enabled() -> bool {
    load_preferences().repo_map_on
}

pub fn repo_map_budget() -> u32 {
    clamp_budget(load_preferences().repo_map_budget)
}

pub fn delta_enabled() -> bool {
    !load_preferences().delta_off
}

pub fn tool_output_trim_enabled() -> bool {
    !load_preferences().tool_output_trim_off
}

pub fn shorten_output_enabled() -> bool {
    !load_preferences().shorten_output_off
}

pub fn set_shorten_output_enabled(enabled: bool) {
    let mut preferences = load_preferences();
    preferences.shorten_output_off = !enabled;
    save_preferences(&preferences);
}

pub fn set_delta_enabled(enabled: bool) {
    let mut preferences = load_preferences();
    preferences.delta_off = !enabled;
    save_preferences(&preferences);
}

pub fn set_tool_output_trim_enabled(enabled: bool) {
    let mut preferences = load_preferences();
    preferences.tool_output_trim_off = !enabled;
    save_preferences(&preferences);
}

pub const MIN_TOOL_OUTPUT_TOKENS: u32 = 500;
pub const MAX_TOOL_OUTPUT_TOKENS: u32 = 8000;

pub fn tool_output_max_tokens() -> u32 {
    clamp_tool_output_tokens(load_preferences().tool_output_max_tokens)
}

pub fn set_tool_output_max_tokens(tokens: u32) {
    let mut preferences = load_preferences();
    preferences.tool_output_max_tokens = clamp_tool_output_tokens(tokens);
    save_preferences(&preferences);
}

pub fn clamp_tool_output_tokens(tokens: u32) -> u32 {
    if tokens == 0 { DEFAULT_TOOL_OUTPUT_TOKENS } else { tokens.clamp(MIN_TOOL_OUTPUT_TOKENS, MAX_TOOL_OUTPUT_TOKENS) }
}

/// The project brain for agents: its tools, the brain-first rules, the brain map and the live feed.
pub fn brain_enabled() -> bool {
    !load_preferences().brain_off
}

pub fn set_brain_enabled(enabled: bool) {
    let mut preferences = load_preferences();
    preferences.brain_off = !enabled;
    save_preferences(&preferences);
}

pub fn brain_side_open() -> bool {
    !load_preferences().brain_side_hidden
}

pub fn set_brain_side_open(open: bool) {
    let mut preferences = load_preferences();
    preferences.brain_side_hidden = !open;
    save_preferences(&preferences);
}

pub fn set_repo_map_enabled(enabled: bool) {
    let mut preferences = load_preferences();
    preferences.repo_map_on = enabled;
    save_preferences(&preferences);
}

pub fn set_repo_map_budget(budget: u32) {
    let mut preferences = load_preferences();
    preferences.repo_map_budget = clamp_budget(budget);
    save_preferences(&preferences);
}

pub fn clamp_budget(budget: u32) -> u32 {
    if budget == 0 { DEFAULT_REPO_MAP_BUDGET } else { budget.clamp(MIN_REPO_MAP_BUDGET, MAX_REPO_MAP_BUDGET) }
}

pub const DEFAULT_COMPACT_PERCENT: u32 = 80;
pub const MIN_COMPACT_PERCENT: u32 = 50;
pub const MAX_COMPACT_PERCENT: u32 = 95;

pub fn compact_threshold_percent() -> u32 {
    clamp_compact_percent(load_preferences().compact_threshold_percent)
}

pub fn set_compact_threshold_percent(percent: u32) {
    let mut preferences = load_preferences();
    preferences.compact_threshold_percent = clamp_compact_percent(percent);
    save_preferences(&preferences);
}

pub fn clamp_compact_percent(percent: u32) -> u32 {
    if percent == 0 { DEFAULT_COMPACT_PERCENT } else { percent.clamp(MIN_COMPACT_PERCENT, MAX_COMPACT_PERCENT) }
}

pub fn answer_cache_enabled() -> bool {
    load_preferences().answer_cache
}

pub fn set_answer_cache_enabled(enabled: bool) {
    let mut preferences = load_preferences();
    preferences.answer_cache = enabled;
    save_preferences(&preferences);
}

pub const DEFAULT_CHECK_FIX_ROUNDS: u32 = 2;
pub const MAX_CHECK_FIX_ROUNDS: u32 = 5;

pub fn project_checks_enabled() -> bool {
    !load_preferences().project_checks_off
}

pub fn set_project_checks_enabled(enabled: bool) {
    let mut preferences = load_preferences();
    preferences.project_checks_off = !enabled;
    save_preferences(&preferences);
}

pub fn check_fix_rounds() -> u32 {
    clamp_check_fix_rounds(load_preferences().check_fix_rounds)
}

pub fn set_check_fix_rounds(rounds: u32) {
    let mut preferences = load_preferences();
    preferences.check_fix_rounds = rounds.min(MAX_CHECK_FIX_ROUNDS);
    save_preferences(&preferences);
}

/// 0 in the file means "never set": the default. A set 0 is stored as 0 too, so 0 rounds is not offered.
pub fn clamp_check_fix_rounds(rounds: u32) -> u32 {
    if rounds == 0 { DEFAULT_CHECK_FIX_ROUNDS } else { rounds.min(MAX_CHECK_FIX_ROUNDS) }
}

pub fn project_lessons_enabled() -> bool {
    !load_preferences().project_lessons_off
}

pub fn set_project_lessons_enabled(enabled: bool) {
    let mut preferences = load_preferences();
    preferences.project_lessons_off = !enabled;
    save_preferences(&preferences);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fix_rounds_default_and_clamp() {
        assert_eq!(clamp_check_fix_rounds(0), 2);
        assert_eq!(clamp_check_fix_rounds(4), 4);
        assert_eq!(clamp_check_fix_rounds(99), 5);
    }

    #[test]
    fn compact_threshold_defaults_and_clamps() {
        assert_eq!(clamp_compact_percent(0), 80);
        assert_eq!(clamp_compact_percent(10), 50);
        assert_eq!(clamp_compact_percent(99), 95);
        assert_eq!(clamp_compact_percent(70), 70);
    }

    #[test]
    fn zero_budget_means_default() {
        assert_eq!(clamp_budget(0), DEFAULT_REPO_MAP_BUDGET);
    }

    #[test]
    fn trim_limit_defaults_and_clamps() {
        assert_eq!(clamp_tool_output_tokens(0), 2000);
        assert_eq!(clamp_tool_output_tokens(100), 500);
        assert_eq!(clamp_tool_output_tokens(50_000), 8000);
    }

    #[test]
    fn budget_stays_inside_the_slider_range() {
        assert_eq!(clamp_budget(10), MIN_REPO_MAP_BUDGET);
        assert_eq!(clamp_budget(99_999), MAX_REPO_MAP_BUDGET);
        assert_eq!(clamp_budget(2000), 2000);
    }
}
