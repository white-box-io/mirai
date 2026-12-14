use serde_json::{Value, json};

use super::context::{ToolContext, ToolOutput};
use super::paths::{cut_to_char_boundary, optional_usize, required_string, resolve_path};
use crate::provider::ToolSpec;

const MAX_LINES: usize = 2000;
const MAX_BYTES: usize = 100 * 1024;

pub fn spec() -> ToolSpec {
    ToolSpec {
        name: "read".into(),
        description: "Read a text file with numbered lines. Use offset (1-based line) and limit for big files.".into(),
        parameters_schema: json!({
            "type": "object",
            "properties": {
                "path": {"type": "string"},
                "offset": {"type": "integer", "description": "First line to show, 1-based"},
                "limit": {"type": "integer", "description": "Max lines to show"}
            },
            "required": ["path"]
        }),
    }
}

pub async fn run(args: Value, ctx: &ToolContext) -> ToolOutput {
    let raw_path = match required_string(&args, "path") {
        Ok(path) => path,
        Err(output) => return output,
    };
    let path = resolve_path(&ctx.cwd, &raw_path);
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) => return ToolOutput::error(format!("cannot read {}: {error}", path.display())),
    };
    let text = String::from_utf8_lossy(&bytes);
    let offset = optional_usize(&args, "offset").unwrap_or(1).max(1);
    let limit = optional_usize(&args, "limit").unwrap_or(MAX_LINES).min(MAX_LINES);
    ToolOutput::ok(format_numbered(&text, offset, limit))
}

pub fn format_numbered(text: &str, offset: usize, limit: usize) -> String {
    let total_lines = text.lines().count();
    let mut shown = String::new();
    let mut last_shown = offset - 1;
    for (index, line) in text.lines().enumerate().skip(offset - 1).take(limit) {
        let numbered = format!("{:>6}\t{}\n", index + 1, line);
        if shown.len() + numbered.len() > MAX_BYTES {
            shown.push_str(cut_to_char_boundary(&numbered, MAX_BYTES.saturating_sub(shown.len())));
            break;
        }
        shown.push_str(&numbered);
        last_shown = index + 1;
    }
    if last_shown < total_lines {
        shown.push_str(&format!(
            "[showing lines {offset}-{last_shown} of {total_lines}; use offset={} to continue]\n",
            last_shown + 1
        ));
    }
    shown
}
