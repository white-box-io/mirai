//! Which of Mirai's own tools every thread gets, per project (saved in ~/.mirai/project_mcp.json, `worker_mirai_tools`).
//! mirai-mcp lists and runs only the tools of the groups allowed here. The admin server (settings, project
//! setup) and editing rules are for threads you started yourself only (`PARENTLESS_ONLY`), never a group.
//! Uploads go only through the approved gate.

use anyhow::Result;
use serde_json::{Value, json};

const SECTION: &str = "worker_mirai_tools";

/// Tools outside the groups that only a thread without a parent thread may call.
pub const PARENTLESS_ONLY: &[&str] = &["rules_set", "browser_cdp"];

/// Mirai's built-in Browser pane (the `mirai-browser` server) and the project brain (`mirai-brain`, the same
/// names as `project_brain::tools::NAMES`): every agent in every project gets them.
pub const ALWAYS_ON: &[&str] = &[
    "brain_overview", "brain_find", "brain_file", "brain_code", "brain_related", "brain_history", "brain_note",
    "browser_open", "browser_read", "browser_click", "browser_drag", "browser_type", "browser_paste_image", "browser_wait", "browser_ask_ai","browser_press", "browser_scroll", "browser_select", "browser_hover", "browser_navigate", "browser_inspect",
    "browser_eval", "browser_screenshot", "browser_console", "browser_tabs", "browser_snapshot", "browser_network", "browser_guide", "browser_guide_watch", "browser_say", "browser_tour", "browser_scan","browser_guide_clear", "browser_device", "browser_record_start", "browser_record_stop", "window_record_start", "window_record_stop",
    "browser_save_page", "browser_crawl", "browser_design_tokens", "browser_components", "browser_responsive_shots", "browser_tech_stack", "browser_compare",
    "roadmap_propose",
    "team_post", "team_read", "team_add_member", "team_remove_member", "team_note_add", "team_note_done", "team_note_remove", "team_handoff", "team_review",
];

pub struct ToolGroup {
    pub id: &'static str,
    pub label: &'static str,
    pub detail: &'static str,
    pub tools: &'static [&'static str],
    pub on_by_default: bool,
}

pub const GROUPS: &[ToolGroup] = &[
    ToolGroup {
        id: "office",
        label: "Office files",
        detail: "status, check, pull, diff, backup, upload list (never upload)",
        tools: &["office_status", "office_check", "office_pull", "office_diff", "office_backup", "office_upload_list", "office_upload_queue"],
        on_by_default: true,
    },
    ToolGroup {
        id: "upload",
        label: "Upload (you approve)",
        detail: "prepare an upload plan; each upload waits for your Approve in the window",
        tools: &["office_prepare_upload", "office_upload"],
        on_by_default: true,
    },
    ToolGroup {
        id: "memory",
        label: "Rules and todos",
        detail: "read the global and project rules (only threads you started edit them); read, add and tick the project's todos",
        tools: &["rules_get", "todo_list", "todo_add", "todo_update", "repo_map", "lesson_add", "lessons_list"],
        on_by_default: true,
    },
    ToolGroup {
        id: "database",
        label: "Database",
        detail: "mirai-mysql: query (live is read-only), schema, compare, pull tables to local MySQL",
        tools: &["mysql_connections", "mysql_query", "mysql_schema", "mysql_compare", "mysql_pull_tables", "full_output"],
        on_by_default: true,
    },
    ToolGroup {
        id: "orchestration",
        label: "Start and review workers",
        detail: "list threads, start workers (they report back to this thread), wait, read, diff, review (more tokens)",
        tools: &[
            "agents_list", "agent_pick", "templates_list", "threads_list", "task_start", "task_batch", "task_chain", "chain_list", "chain_cancel", "thread_wait", "thread_read",
            "thread_diff", "thread_send", "thread_stop", "review_list", "review_fix", "review_with_worker",
        ],
        on_by_default: true,
    },
];

fn default_groups() -> Vec<String> {
    GROUPS.iter().filter(|group| group.on_by_default).map(|group| group.id.to_string()).collect()
}

/// The group ids on for this project (the defaults when the project never changed them).
/// The old groups "read" and "workers" now live in "orchestration".
pub fn groups_for(folder: &str) -> Vec<String> {
    match crate::project_mcp::read_folder_entry(SECTION, folder) {
        Some(Value::Array(ids)) => {
            let mut ids: Vec<String> = ids.iter().filter_map(|id| id.as_str().map(String::from)).collect();
            let had_old_group = ids.iter().any(|id| id == "read" || id == "workers");
            ids.retain(|id| id != "read" && id != "workers");
            if had_old_group && !ids.iter().any(|id| id == "orchestration") {
                ids.push("orchestration".into());
            }
            ids
        }
        _ => default_groups(),
    }
}

pub fn set_group(folder: &str, group_id: &str, on: bool) -> Result<()> {
    let mut ids = groups_for(folder);
    ids.retain(|id| id != group_id);
    if on {
        ids.push(group_id.to_string());
    }
    crate::project_mcp::write_folder_entry(SECTION, folder, Some(json!(ids)))
}

fn tools_of(group_ids: &[String]) -> Vec<&'static str> {
    let mut tools: Vec<&'static str> = GROUPS.iter().filter(|group| group_ids.iter().any(|id| id == group.id)).flat_map(|group| group.tools.iter().copied()).collect();
    tools.sort_unstable();
    tools.dedup();
    tools
}

/// Tool names a thread in this project may list and call. `parentless` (you started it) adds the rule editing.
pub fn allowed_tools_for(folder: &str, parentless: bool) -> Vec<&'static str> {
    let mut tools = tools_of(&groups_for(folder));
    tools.extend(ALWAYS_ON.iter().copied());
    if parentless {
        tools.extend(PARENTLESS_ONLY.iter().copied());
    }
    tools
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_cover_office_database_and_orchestration() {
        let tools = tools_of(&default_groups());
        assert!(tools.contains(&"office_pull"));
        assert!(tools.contains(&"mysql_query"));
        assert!(tools.contains(&"task_start"));
        assert!(tools.contains(&"review_list"));
        assert!(tools.contains(&"threads_list"));
    }

    #[test]
    fn browser_tools_are_on_even_for_projects_with_saved_groups() {
        let tools = allowed_tools_for("F:/no-such-project-saved-groups", false);
        assert!(tools.contains(&"browser_open") && tools.contains(&"browser_guide"));
        assert!(tools.contains(&"brain_find") && tools.contains(&"brain_note"));
    }

    #[test]
    fn rule_editing_is_never_in_a_group() {
        let every_tool: Vec<&str> = GROUPS.iter().flat_map(|group| group.tools.iter().copied()).collect();
        assert!(PARENTLESS_ONLY.iter().all(|tool| !every_tool.contains(tool)));
        assert!(every_tool.contains(&"rules_get"));
    }

    #[test]
    fn uploads_only_through_the_gate_and_never_settings() {
        let every_tool: Vec<&str> = GROUPS.iter().flat_map(|group| group.tools.iter().copied()).collect();
        assert!(every_tool.iter().all(|tool| !tool.contains("upload_files") && !tool.starts_with("settings_")));
        assert!(every_tool.contains(&"office_upload"));
    }
}
