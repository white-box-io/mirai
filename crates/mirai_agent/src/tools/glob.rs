use std::path::Path;

use serde_json::{Value, json};

use super::context::{ToolContext, ToolOutput};
use super::paths::{display_relative, optional_string, required_string, resolve_path};
use super::walk::build_walker;
use crate::provider::ToolSpec;

const MAX_FILES: usize = 500;

pub fn spec() -> ToolSpec {
    ToolSpec {
        name: "glob".into(),
        description: "List files matching a glob like '**/*.rs'. Respects .gitignore.".into(),
        parameters_schema: json!({
            "type": "object",
            "properties": {
                "pattern": {"type": "string"},
                "path": {"type": "string", "description": "Folder to search, default is the working folder"}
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
    let root = match optional_string(&args, "path") {
        Some(raw_path) => resolve_path(&ctx.cwd, &raw_path),
        None => ctx.cwd.clone(),
    };
    let cwd = ctx.cwd.clone();
    let listing = tokio::task::spawn_blocking(move || list_matching_files(&cwd, &root, &pattern)).await;
    match listing {
        Ok(Ok(text)) => ToolOutput::ok(text),
        Ok(Err(message)) => ToolOutput::error(message),
        Err(error) => ToolOutput::error(format!("glob failed: {error}")),
    }
}

fn list_matching_files(cwd: &Path, root: &Path, pattern: &str) -> Result<String, String> {
    let walker = build_walker(root, Some(pattern))?;
    let mut files: Vec<String> = Vec::new();
    let mut hit_cap = false;
    for entry in walker.flatten() {
        if !entry.file_type().is_some_and(|file_type| file_type.is_file()) {
            continue;
        }
        if files.len() >= MAX_FILES {
            hit_cap = true;
            break;
        }
        files.push(display_relative(cwd, entry.path()));
    }
    files.sort();
    if files.is_empty() {
        return Ok("no files matched".to_string());
    }
    let mut text = files.join("\n");
    if hit_cap {
        text.push_str(&format!("\n[stopped at {MAX_FILES} files; use a narrower pattern]"));
    }
    Ok(text)
}
