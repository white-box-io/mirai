//! Token-saving tools: `repo_map` (project outline), and trimming of long command, log and SQL results.

use context::saved_outputs::{SAVED_OUTPUTS_KEPT, SavedOutputs, saved_outputs};
use hub::{HubCall, HubHandle};
use serde_json::{Value, json};

/// Tools whose result is command, log or query output. File-reading tools are never in this list.
const OUTPUT_TOOLS: &[&str] = &["mysql_query"];

pub fn tool_list() -> Vec<Value> {
    vec![
        full_output_tool(),
        json!({
        "name": "lesson_add",
        "description": "Save one short lesson (one line) for this project, like a mistake to avoid or a rule of the codebase. The best lessons are added to new threads in this project.",
        "inputSchema": { "type": "object", "required": ["text"], "properties": {
            "text": { "type": "string", "description": "The lesson, one line" },
            "folder": { "type": "string", "description": "Project folder (default: this session's project)" }
        } }
        }),
        json!({
        "name": "lessons_list",
        "description": "The saved lessons of this project, best first (pinned, then most used).",
        "inputSchema": { "type": "object", "required": [], "properties": {
            "folder": { "type": "string", "description": "Project folder (default: this session's project)" }
        } }
        }),
        json!({
        "name": "repo_map",
        "description": "Outline of the project: files and their functions, classes and methods with line numbers. Cheaper than searching. Optional path filter and token budget.",
        "inputSchema": { "type": "object", "required": [], "properties": {
            "folder": { "type": "string", "description": "Project folder (default: this session's project)" },
            "path": { "type": "string", "description": "Only files whose path contains this text, like src/hub" },
            "budget": { "type": "integer", "description": "Outline size in tokens (default: the setting, 1500)" }
        } }
        }),
    ]
}

fn full_output_tool() -> Value {
    json!({
        "name": "full_output",
        "description": "The full, untrimmed text of a tool result that ended with '[trimmed N lines — call full_output with id X for all]'.",
        "inputSchema": { "type": "object", "required": ["id"], "properties": { "id": { "type": "string", "description": "The id from the trimmed result, like out3" } } }
    })
}

pub async fn run_repo_map(hub: &HubHandle, arguments: &Value, caller_thread: Option<&str>) -> Value {
    let Some(folder) = project_folder(hub, arguments, caller_thread).await else {
        return json!({ "error": "folder is required (no project for this session)" });
    };
    if !std::path::Path::new(&folder).is_dir() {
        return json!({ "error": format!("{folder} is not a folder") });
    }
    let filter = arguments.get("path").and_then(Value::as_str).unwrap_or_default().to_string();
    let budget = arguments.get("budget").and_then(Value::as_u64).map_or_else(agent::context_prefs::repo_map_budget, |budget| agent::context_prefs::clamp_budget(budget as u32)) as usize;
    let outline = tokio::task::spawn_blocking(move || context::RepoMap::load_or_scan(std::path::Path::new(&folder)).filtered(&filter).render(budget)).await;
    match outline {
        Ok(outline) if outline.is_empty() => json!({ "outline": "", "note": "no files with symbols matched" }),
        Ok(outline) => json!({ "outline": outline, "note": "Outline only; read files before editing them." }),
        Err(error) => json!({ "error": error.to_string() }),
    }
}

pub async fn run_lesson(hub: &HubHandle, name: &str, arguments: &Value, caller_thread: Option<&str>) -> Value {
    let Some(folder) = project_folder(hub, arguments, caller_thread).await else {
        return json!({ "error": "folder is required (no project for this session)" });
    };
    let root = std::path::PathBuf::from(hub.read().lessons_root(&folder));
    if name == "lessons_list" {
        let lessons = context::lessons::load(&root);
        let list: Vec<Value> = context::lessons::ranked(&lessons).iter().map(|lesson| json!({ "id": lesson.id, "text": lesson.text, "pinned": lesson.pinned, "uses": lesson.uses })).collect();
        return json!({ "lessons": list });
    }
    let Some(text) = arguments.get("text").and_then(Value::as_str).filter(|text| !text.trim().is_empty()) else { return json!({ "error": "text is required" }) };
    match context::lessons::add(&root, text, caller_thread.unwrap_or_default()) {
        Some(lesson) => json!({ "added": true, "id": lesson.id, "text": lesson.text }),
        None => json!({ "added": false, "note": "the same lesson is already saved" }),
    }
}

async fn project_folder(hub: &HubHandle, arguments: &Value, caller_thread: Option<&str>) -> Option<String> {
    if let Some(folder) = arguments.get("folder").and_then(Value::as_str).filter(|folder| !folder.trim().is_empty()) {
        return Some(folder.to_string());
    }
    let summary = hub.call(HubCall::ReadThread { thread_id: caller_thread?.to_string() }).await.ok()?;
    summary.get("cwd").and_then(Value::as_str).map(String::from)
}

/// Long command, log or SQL output is cut down to the setting's token limit; the full text stays
/// available through `full_output`. Other tools (file reads, diffs, code) pass through.
pub fn trim_result(tool_name: &str, result: Value) -> Value {
    if !OUTPUT_TOOLS.contains(&tool_name) {
        return result;
    }
    let mut store = saved_outputs();
    let result = shorten_output(tool_name, result, &mut store);
    if !agent::context_prefs::tool_output_trim_enabled() {
        return result;
    }
    let max_tokens = agent::context_prefs::tool_output_max_tokens() as usize;
    trim_to(result, max_tokens, &mut store)
}

/// Runs the `compress` filters on the result text. A shortened result keeps its original for `full_output`.
fn shorten_output(tool_name: &str, result: Value, store: &mut SavedOutputs) -> Value {
    if !agent::context_prefs::shorten_output_enabled() {
        return result;
    }
    let readable = serde_json::to_string_pretty(&result).unwrap_or_default();
    match context::saved_outputs::shorten_and_save(tool_name, &readable, None, store) {
        Some(shortened) => json!({ "shortened": true, "output": shortened }),
        None => result,
    }
}

pub fn trim_to(result: Value, max_tokens: usize, store: &mut SavedOutputs) -> Value {
    let compact = serde_json::to_string(&result).unwrap_or_default();
    if context::estimate(&compact) <= max_tokens {
        return result;
    }
    let readable = serde_json::to_string_pretty(&result).unwrap_or(compact);
    let trimmed = context::trim(&readable, max_tokens);
    let cut_lines = readable.lines().count().saturating_sub(trimmed.lines().count());
    let id = store.save(readable);
    json!({ "trimmed": true, "output": format!("{trimmed}\n[trimmed {cut_lines} lines — call full_output with id {id} for all]") })
}

pub fn run_full_output(arguments: &Value) -> Value {
    let Some(id) = arguments.get("id").and_then(Value::as_str) else { return json!({ "error": "id is required" }) };
    match saved_outputs().get(id) {
        Some(text) => json!({ "id": id, "text": text }),
        None => json!({ "error": format!("no saved output {id} (only the last {SAVED_OUTPUTS_KEPT} are kept)") }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_results_are_untouched() {
        let result = json!({ "rows": [[1, 2]] });
        assert_eq!(trim_to(result.clone(), 500, &mut SavedOutputs::new()), result);
    }

    #[test]
    fn long_results_are_cut_marked_and_saved_in_full() {
        let rows: Vec<Value> = (0..2000).map(|number| json!([number, "row text that repeats"])).collect();
        let result = json!({ "rows": rows });
        let full = serde_json::to_string_pretty(&result).unwrap();
        let mut store = SavedOutputs::new();
        let trimmed = trim_to(result, 300, &mut store);
        let output = trimmed["output"].as_str().unwrap();
        assert_eq!(trimmed["trimmed"], json!(true));
        assert!(output.contains("[trimmed ") && output.ends_with("call full_output with id out1 for all]"));
        assert_eq!(store.get("out1"), Some(full.as_str()));
    }

    #[test]
    fn file_reads_diffs_and_code_are_never_trimmed() {
        let rows: Vec<Value> = (0..2000).map(|number| json!(number)).collect();
        let result = json!({ "text": rows });
        for tool in ["thread_read", "thread_diff", "office_pull", "office_diff", "mysql_compare"] {
            assert_eq!(trim_result(tool, result.clone()), result);
        }
    }
}
