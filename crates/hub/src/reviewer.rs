pub fn review_prompt(task: &str, diff: &str) -> String {
    let task_part: String = task.chars().take(2000).collect();
    let diff_part: String = diff.chars().take(30000).collect();
    let cut_suffix = if diff.chars().nth(30000).is_some() {
        "\n... diff cut ..."
    } else {
        ""
    };
    format!(
        "READ-ONLY REVIEW. Do NOT edit any file. Do NOT use SSH or any server.\n\
         Review this diff for bugs, missing cases, broken style and security holes.\n\
         Reply first with VERDICT: ok or VERDICT: fix, then at most 8 one-line findings as file:line - problem.\n\n\
         Task the worker was given:\n{task_part}\n\nDiff:\n{diff_part}{cut_suffix}"
    )
}

#[cfg(test)]
mod tests {
    use super::review_prompt;

    #[test]
    fn includes_read_only_and_task() {
        let prompt = review_prompt("Fix login bug", "diff --git a/a.rs b/a.rs");
        assert!(prompt.contains("READ-ONLY"));
        assert!(prompt.contains("Fix login bug"));
        assert!(!prompt.contains("... diff cut ..."));
    }

    #[test]
    fn cuts_long_diff() {
        let long_diff = "a".repeat(30050);
        let prompt = review_prompt("Check", &long_diff);
        assert!(prompt.contains("... diff cut ..."));
    }
}
