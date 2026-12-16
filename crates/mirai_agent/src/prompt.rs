const BASE_PROMPT: &str = "You are a coding worker on a Windows machine. Work inside the given project folder.
Use the tools to do the task: read, write, edit, grep, glob, shell.
Tools named mcp__<server>__<tool> come from MCP servers in Mirai; use them when they fit the task.
Read a file before you edit it. Copy old_text exactly when you edit.
Use edit for small changes; never rewrite a whole file you already edited.
Do not ask questions; make the most reasonable choice and continue.
Keep replies short. When you finish, summarize what you changed and what you checked.";

pub fn system_prompt(extra_rules: Option<&str>) -> String {
    match extra_rules.map(str::trim).filter(|rules| !rules.is_empty()) {
        Some(rules) => format!("{BASE_PROMPT}\n\nProject rules:\n{rules}"),
        None => BASE_PROMPT.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn extra_rules_are_appended() {
        let prompt = system_prompt(Some("Use tabs."));
        assert!(prompt.contains("Project rules:\nUse tabs."));
    }

    #[::core::prelude::v1::test]
    fn blank_rules_are_ignored() {
        assert_eq!(system_prompt(Some("  ")), system_prompt(None));
    }
}
