use serde_json::{Value, json};

use super::context::{ToolContext, ToolOutput};
use super::paths::{cut_to_char_boundary, optional_usize, required_string, resolve_path};
use crate::provider::ToolSpec;

const MAX_LINES: usize = 2000;
const MAX_BYTES: usize = 100 * 1024;

pub fn spec() -> ToolSpec {
    ToolSpec {
        name: "read".into(),
        description: "Read a text file with numbered lines. Use offset (1-based line) and limit for big files. \
Reading the same unchanged lines again in this session answers \"unchanged\"; set force if they were trimmed from your context.".into(),
        parameters_schema: json!({
            "type": "object",
            "properties": {
                "path": {"type": "string"},
                "offset": {"type": "integer", "description": "First line to show, 1-based"},
                "limit": {"type": "integer", "description": "Max lines to show"},
                "force": {"type": "boolean", "description": "Send the lines even if they are unchanged since your last read"}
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
    let force = args.get("force").and_then(Value::as_bool).unwrap_or(false);
    let key = (path.clone(), offset, limit);
    let hash = content_hash(&bytes);
    let seen_before = {
        let mut reads = ctx.reads.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        reads.insert(key, hash) == Some(hash)
    };
    if seen_before && !force {
        return ToolOutput::ok(format!(
            "Unchanged since you read these lines of {} earlier in this session; use that result. If it was trimmed from your context, read again with force=true.",
            path.display()
        ));
    }
    ToolOutput::ok(format_numbered(&text, offset, limit))
}

/// FNV-1a: cheap, and enough to tell whether a file changed between two reads.
fn content_hash(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)) ^ bytes.len() as u64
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
