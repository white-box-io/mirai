//! What every new session starts with: the global rules, the project's rules, and the pinned files that fit.
//! Mirai keeps no lessons, playbooks or knowledge files any more. A project keeps its own docs in `_Memory/`
//! (see the default rules in `brain.rs`); Mirai never reads or writes them.

use std::path::Path;

use crate::brain::{self, Project};

/// Rough tokens for prose and code: about four characters each.
pub fn estimate_tokens(text: &str) -> usize {
    text.chars().count().div_ceil(4)
}

/// What a new session may carry before Mirai leaves pinned files out.
pub const SESSION_BUDGET_TOKENS: usize = 6000;

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).map(|text| text.trim().to_string()).unwrap_or_default()
}

/// Global rules, project rules and the note about Windows tools: the text every new session starts with.
pub fn session_rules(projects: &[Project], project_folder: Option<&str>, cwd: &str) -> String {
    [brain::session_rules(projects, project_folder, cwd), crate::windows_tools::session_note().to_string()]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// Where a thread's running summary lives, as a forward-slash path.
pub fn session_file_path(project_folder: &str, session_file: &str) -> String {
    format!("{}/_Memory/sessions/{session_file}", project_folder.trim_end_matches(['/', '\\']).replace('\\', "/"))
}

/// The rule that makes the agent keep a running summary of the thread.
pub fn session_summary_rule(path: &str) -> String {
    format!(
        "Keep a running session summary at {path}. Create the folder if missing. After each reply that changes something, append a short entry: files touched, what we were doing, the outcome, decisions made. Keep it brief."
    )
}

/// Pinned files that fit in what is left of the budget after the rules, in their pinned order.
/// Returns (kept, left out).
pub fn pinned_within_budget(rules_tokens: usize, pinned: &[String]) -> (Vec<String>, Vec<String>) {
    let mut used = rules_tokens;
    let mut kept = Vec::new();
    let mut left_out = Vec::new();
    for file in pinned {
        let tokens = estimate_tokens(&read(Path::new(file)));
        if used + tokens <= SESSION_BUDGET_TOKENS {
            used += tokens;
            kept.push(file.clone());
        } else {
            left_out.push(file.clone());
        }
    }
    (kept, left_out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn budget_leaves_out_what_does_not_fit() {
        let folder = std::env::temp_dir().join(format!("mirai-memory-budget-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let small = folder.join("small.md");
        let large = folder.join("large.md");
        std::fs::write(&small, "a".repeat(400)).unwrap();
        std::fs::write(&large, "b".repeat(SESSION_BUDGET_TOKENS * 4)).unwrap();
        let files = vec![small.to_string_lossy().into_owned(), large.to_string_lossy().into_owned()];
        let (kept, left_out) = pinned_within_budget(100, &files);
        assert_eq!(kept.len(), 1);
        assert_eq!(left_out.len(), 1);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn session_rules_join_global_and_project_rules() {
        let projects = vec![Project { title: "a".into(), folder: "F:\\work".into(), worker_rules: "project rule".into(), ..Default::default() }];
        let rules = session_rules(&projects, Some("F:\\work"), "F:\\work");
        assert!(rules.contains("project rule"));
    }
}
