use serde_json::{Value, json};

use super::context::{ToolContext, ToolOutput};
use super::paths::{required_string, resolve_path};
use crate::provider::ToolSpec;

pub fn spec() -> ToolSpec {
    ToolSpec {
        name: "write".into(),
        description: "Write a file (creates folders, replaces existing content).".into(),
        parameters_schema: json!({
            "type": "object",
            "properties": {
                "path": {"type": "string"},
                "content": {"type": "string"}
            },
            "required": ["path", "content"]
        }),
    }
}

pub async fn run(args: Value, ctx: &ToolContext) -> ToolOutput {
    let raw_path = match required_string(&args, "path") {
        Ok(path) => path,
        Err(output) => return output,
    };
    let content = match required_string(&args, "content") {
        Ok(content) => content,
        Err(output) => return output,
    };
    let path = resolve_path(&ctx.cwd, &raw_path);
    if let Some(parent) = path.parent() {
        if let Err(error) = std::fs::create_dir_all(parent) {
            return ToolOutput::error(format!("cannot create folder {}: {error}", parent.display()));
        }
    }
    match std::fs::write(&path, &content) {
        Ok(()) => ToolOutput::ok(format!("wrote {} bytes to {}", content.len(), path.display())),
        Err(error) => ToolOutput::error(format!("cannot write {}: {error}", path.display())),
    }
}
