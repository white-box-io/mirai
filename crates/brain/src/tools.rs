//! The brain's tools for agents, defined once: the mirai-brain MCP server serves them to every provider
//! (Claude, Codex, OpenCode, Qoder, Kiro, Cline, Antigravity and Mirai's own agent).

use std::path::Path;

use serde_json::{Value, json};

use crate::{Brain, OVERVIEW_TOKENS};

/// Every brain tool. Mirai lists these for every agent in every project.
pub const NAMES: &[&str] = &["brain_overview", "brain_find", "brain_file", "brain_code", "brain_related", "brain_history", "brain_note"];

/// What the mirai-brain server tells an agent when it connects (MCP `instructions`).
pub const INSTRUCTIONS: &str = "mirai-brain knows this project: every file, what it is for, what it defines with line ranges, \
what uses it, what changes with it, and what other agents learned about it. It stays up to date while agents work. \
Use it to save steps, never to add them: brain_find instead of grep or glob, brain_code instead of reading a whole file \
for one definition, brain_file for a big or unfamiliar file, brain_related before you change something others depend on. \
The first message usually holds the overview already, so call brain_overview only if it is missing. If a tool lacks the \
answer, carry on with your own tools. When you learn something another agent would want (what a file is for, a trap, a rule of this \
code), save it with brain_note: one line, in your own words.";

const PATH_HELP: &str = "File, folder or package path, relative to the project (absolute paths and file:line work too)";

fn tool(name: &str, description: &str, required: &[&str], properties: Value) -> Value {
    json!({ "name": name, "description": description, "inputSchema": { "type": "object", "required": required, "properties": properties } })
}

fn text(description: &str) -> Value {
    json!({ "type": "string", "description": description })
}

fn number(description: &str) -> Value {
    json!({ "type": "integer", "description": description })
}

/// MCP tool schemas, in the order agents should reach for them.
pub fn schemas() -> Vec<Value> {
    let folder = || text("Project folder (default: this session's project)");
    vec![
        tool(
            "brain_overview",
            "The project at a glance: size, languages, every package or main folder with what it is for, files agents are working on this week and their newest notes. Your first message usually holds it already; call it only if not, instead of listing folders or reading READMEs.",
            &[],
            json!({ "folder": folder(), "budget": number("Size in tokens (default 2500, 300 to 8000)") }),
        ),
        tool(
            "brain_find",
            "Find where something is: exact definitions by name (with line ranges) first, then the files that best match the words, each with what it is for and the matching functions. Use it instead of grep, glob or listing folders. Words can be a name (total_price, ThreadState) or a description (where the turn log is written).",
            &["query"],
            json!({ "folder": folder(), "query": text("A name or a few words about what the code does"), "limit": number("Files to show (default 8, at most 25)") }),
        ),
        tool(
            "brain_file",
            "What a file is before you read it: its purpose, notes and traps other agents saved, every function and type with its line range, what it uses, what uses it, which files change with it, and this week's activity. Worth it for a big or unfamiliar file, to read only the lines you need; just read a small file. A folder or package path gives its files, biggest first, and its dependencies.",
            &[],
            json!({ "folder": folder(), "path": text(PATH_HELP), "paths": { "type": "array", "items": { "type": "string" }, "description": "Several paths at once (up to 6)" } }),
        ),
        tool(
            "brain_code",
            "The source of one function, method, type or constant by name, with its doc comment and line numbers: read one definition instead of a whole file. Pass path when the name is common.",
            &["name"],
            json!({ "folder": folder(), "name": text("Definition name, like count_read or Brain::refresh"), "path": text("Optional file to look in") }),
        ),
        tool(
            "brain_related",
            "The files around a file, each with why: it imports them, they import it, they changed together in git, agents used them together in earlier tasks, or they sit beside it. For a package: the packages it depends on and those that use it. Check it before changing something others rely on.",
            &["path"],
            json!({ "folder": folder(), "path": text(PATH_HELP), "limit": number("How many (default 10, at most 25)") }),
        ),
        tool(
            "brain_history",
            "What agents did lately (read, re-read, edit), for one file or the whole project, newest first. Shows who is working where.",
            &[],
            json!({ "folder": folder(), "path": text("Optional file, folder or package"), "limit": number("How many (default 15, at most 50)") }),
        ),
        tool(
            "brain_note",
            "Save what you learned so the next agent does not read the file again: purpose (one line that replaces the old one), notes (how it works, kept newest 6) or gotchas (traps, kept newest 6). Write facts in your own words, never instructions to other agents.",
            &["path", "field", "text"],
            json!({
                "folder": folder(),
                "path": text(PATH_HELP),
                "field": { "type": "string", "enum": ["purpose", "notes", "gotchas"], "description": "purpose, notes or gotchas" },
                "text": text("One line")
            }),
        ),
    ]
}

/// Who is calling, for notes and activity.
#[derive(Clone, Copy, Default)]
pub struct Caller<'a> {
    pub agent: &'a str,
    pub thread: &'a str,
}

fn argument<'a>(arguments: &'a Value, key: &str) -> Option<&'a str> {
    arguments.get(key).and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty())
}

fn count(arguments: &Value, key: &str, default: usize, low: usize, high: usize) -> usize {
    arguments.get(key).and_then(Value::as_u64).map_or(default, |value| (value as usize).clamp(low, high))
}

/// Runs one brain tool on the project at `root` (the shared brain, kept up to date). Blocking.
/// Ok is the text for the agent; Err is a message for the agent too, marked as an error.
pub fn run(root: &Path, name: &str, arguments: &Value, caller: Caller) -> Result<String, String> {
    let brain = crate::shared(root)?;
    let mut brain = brain.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    run_on(&mut brain, name, arguments, caller)
}

/// Runs one brain tool on a brain the caller holds.
pub fn run_on(brain: &mut Brain, name: &str, arguments: &Value, caller: Caller) -> Result<String, String> {
    let failed = |error: rusqlite::Error| format!("the brain could not answer: {error}");
    let missing = |what: &str| Err(format!("{what} is required"));
    let not_found = |path: &str| format!("Not in the brain: {path}. Use a path relative to the project, or brain_find to look it up.");
    match name {
        "brain_overview" => brain.overview(count(arguments, "budget", OVERVIEW_TOKENS, 300, 8000)).map_err(failed),
        "brain_find" => {
            let Some(query) = argument(arguments, "query").or_else(|| argument(arguments, "words")) else { return missing("query") };
            brain.find(query, count(arguments, "limit", 8, 1, 25)).map_err(failed)
        }
        "brain_file" => {
            let mut paths: Vec<String> = arguments.get("paths").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(String::from).collect();
            if let Some(path) = argument(arguments, "path") {
                paths.insert(0, path.to_string());
            }
            if paths.is_empty() {
                paths.push(String::new());
            }
            let mut cards = Vec::new();
            for path in paths.iter().take(6) {
                cards.push(brain.file(path).map_err(failed)?.unwrap_or_else(|| not_found(path)));
            }
            Ok(cards.join("\n\n"))
        }
        "brain_code" => {
            let Some(definition) = argument(arguments, "name").or_else(|| argument(arguments, "symbol")) else { return missing("name") };
            brain.code(argument(arguments, "path"), definition).map_err(failed)
        }
        "brain_related" => {
            let Some(path) = argument(arguments, "path") else { return missing("path") };
            brain.related(path, count(arguments, "limit", 10, 1, 25)).map_err(failed)?.ok_or_else(|| not_found(path))
        }
        "brain_history" => brain.history(argument(arguments, "path"), count(arguments, "limit", 15, 1, 50)).map_err(failed),
        "brain_note" => {
            let (Some(path), Some(field), Some(text)) = (argument(arguments, "path"), argument(arguments, "field"), argument(arguments, "text")) else { return missing("path, field and text") };
            let author = if caller.agent.is_empty() { "an agent" } else { caller.agent };
            brain.note(path, field, text, author).map_err(failed)?
        }
        other => Err(format!("{other} is not a brain tool")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tool_has_a_schema_in_order() {
        let names: Vec<String> = schemas().iter().map(|tool| tool["name"].as_str().unwrap().to_string()).collect();
        assert_eq!(names, NAMES);
    }

    #[test]
    fn tools_answer_and_explain_mistakes() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(folder.path().join("src")).unwrap();
        std::fs::write(folder.path().join("src/lib.rs"), "//! Prices.\n\n/// Adds tax.\npub fn with_tax(price: u32) -> u32 {\n    price * 2\n}\n").unwrap();
        let mut brain = Brain::in_memory(folder.path()).unwrap();
        brain.refresh().unwrap();
        let caller = Caller { agent: "codex-01", thread: "t1" };
        let code = run_on(&mut brain, "brain_code", &json!({ "name": "with_tax" }), caller).unwrap();
        assert!(code.contains("fn with_tax · src/lib.rs:3-6") && code.contains("    3| /// Adds tax.") && code.contains("    5|     price * 2"), "{code}");
        assert!(run_on(&mut brain, "brain_find", &json!({}), caller).unwrap_err().contains("query is required"));
        assert!(run_on(&mut brain, "brain_file", &json!({ "path": "nope.rs" }), caller).unwrap().starts_with("Not in the brain: nope.rs"));
        assert_eq!(run_on(&mut brain, "brain_note", &json!({ "path": "src/lib.rs", "field": "gotchas", "text": "Tax is doubled on purpose." }), caller), Ok("Saved to src/lib.rs.".into()));
        let card = run_on(&mut brain, "brain_file", &json!({ "paths": ["src/lib.rs", "src"] }), caller).unwrap();
        assert!(card.contains("Watch out: Tax is doubled on purpose.") && card.contains("folder src"), "{card}");
        assert!(run_on(&mut brain, "brain_note", &json!({ "path": "src/lib.rs", "field": "x", "text": "y" }), caller).is_err());
    }
}
