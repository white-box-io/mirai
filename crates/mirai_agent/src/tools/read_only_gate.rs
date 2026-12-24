//! Plan-first mode: while a session is read-only, the tools that change files or run commands are refused.

use super::context::ToolOutput;

const CHANGING_TOOLS: &[&str] = &["write", "edit", "shell"];

/// The built-in tools that change files or run commands.
pub fn changes_things(tool_name: &str) -> bool {
    CHANGING_TOOLS.contains(&tool_name)
}

/// The refusal to hand the model, or None when the tool may run.
pub fn refusal(tool_name: &str, read_only: bool) -> Option<ToolOutput> {
    if !read_only || !changes_things(tool_name) {
        return None;
    }
    Some(ToolOutput::error(format!(
        "'{tool_name}' is refused: plan first mode is read-only until the user approves the roadmap. Read and search only, then call roadmap_propose."
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changing_tools_are_refused_only_when_read_only() {
        for tool in ["write", "edit", "shell"] {
            assert!(refusal(tool, true).is_some_and(|output| output.is_error && output.text.contains("roadmap_propose")));
            assert!(refusal(tool, false).is_none());
        }
    }

    #[test]
    fn reading_and_other_tools_always_run() {
        for tool in ["read", "grep", "glob", "roadmap_propose", "mcp_tool"] {
            assert!(refusal(tool, true).is_none(), "{tool}");
        }
    }
}
