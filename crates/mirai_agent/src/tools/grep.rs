use std::path::Path;

use regex::Regex;
use serde_json::{Value, json};

use super::context::{ToolContext, ToolOutput};
use super::paths::{cut_to_char_boundary, display_relative, optional_string, required_string, resolve_path};
use super::walk::build_walker;
use crate::provider::ToolSpec;

const MAX_MATCHES: usize = 200;
const MAX_LINE_BYTES: usize = 300;
const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;

pub fn spec() -> ToolSpec {
    ToolSpec {
        name: "grep".into(),
        description: "Search file contents with a regex. Respects .gitignore. Shows path:line:text.".into(),
        parameters_schema: json!({
            "type": "object",
            "properties": {
                "pattern": {"type": "string", "description": "Regex"},
                "path": {"type": "string", "description": "File or folder, default is the working folder"},
                "glob": {"type": "string", "description": "Only files matching this glob, like '*.rs'"}
            },
            "required": ["pattern"]
        }),
    }
}

pub async fn run(args: Value, ctx: &ToolContext) -> ToolOutput {
    let pattern = match required_string(&args, "pattern") {
        Ok(pattern) => pattern,
        Err(output) => return output,
    };
    let regex = match Regex::new(&pattern) {
        Ok(regex) => regex,
        Err(error) => return ToolOutput::error(format!("bad regex: {error}")),
    };
    let root = match optional_string(&args, "path") {
        Some(raw_path) => resolve_path(&ctx.cwd, &raw_path),
        None => ctx.cwd.clone(),
    };
    let glob = optional_string(&args, "glob");
    let cwd = ctx.cwd.clone();
    let search = tokio::task::spawn_blocking(move || search_files(&cwd, &root, &regex, glob.as_deref())).await;
    match search {
        Ok(Ok(text)) => ToolOutput::ok(text),
        Ok(Err(message)) => ToolOutput::error(message),
        Err(error) => ToolOutput::error(format!("grep failed: {error}")),
    }
}

fn search_files(cwd: &Path, root: &Path, regex: &Regex, glob: Option<&str>) -> Result<String, String> {
    let walker = build_walker(root, glob)?;
    let mut matches: Vec<String> = Vec::new();
    let mut hit_cap = false;
    for entry in walker.flatten() {
        if !entry.file_type().is_some_and(|file_type| file_type.is_file()) {
            continue;
        }
        let Some(text) = read_small_text_file(entry.path()) else { continue };
        let shown_path = display_relative(cwd, entry.path());
        for (index, line) in text.lines().enumerate() {
            if !regex.is_match(line) {
                continue;
            }
            if matches.len() >= MAX_MATCHES {
                hit_cap = true;
                break;
            }
            matches.push(format!("{shown_path}:{}:{}", index + 1, cut_to_char_boundary(line, MAX_LINE_BYTES)));
        }
        if hit_cap {
            break;
        }
    }
    if matches.is_empty() {
        return Ok("no matches".to_string());
    }
    let mut text = matches.join("\n");
    if hit_cap {
        text.push_str(&format!("\n[stopped at {MAX_MATCHES} matches; narrow the pattern or path]"));
    }
    Ok(text)
}

fn read_small_text_file(path: &Path) -> Option<String> {
    let size = std::fs::metadata(path).ok()?.len();
    if size > MAX_FILE_BYTES {
        return None;
    }
    std::fs::read_to_string(path).ok()
}
