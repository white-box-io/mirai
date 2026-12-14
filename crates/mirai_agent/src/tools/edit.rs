use serde_json::{Value, json};

use super::context::{ToolContext, ToolOutput};
use super::paths::{optional_bool, required_string, resolve_path};
use crate::provider::ToolSpec;

pub fn spec() -> ToolSpec {
    ToolSpec {
        name: "edit".into(),
        description: "Replace exact text in a file. old_text must match exactly once unless replace_all is true.".into(),
        parameters_schema: json!({
            "type": "object",
            "properties": {
                "path": {"type": "string"},
                "old_text": {"type": "string"},
                "new_text": {"type": "string"},
                "replace_all": {"type": "boolean"}
            },
            "required": ["path", "old_text", "new_text"]
        }),
    }
}

pub async fn run(args: Value, ctx: &ToolContext) -> ToolOutput {
    let raw_path = match required_string(&args, "path") {
        Ok(path) => path,
        Err(output) => return output,
    };
    let old_text = match required_string(&args, "old_text") {
        Ok(text) => text,
        Err(output) => return output,
    };
    let new_text = match required_string(&args, "new_text") {
        Ok(text) => text,
        Err(output) => return output,
    };
    let replace_all = optional_bool(&args, "replace_all");
    let path = resolve_path(&ctx.cwd, &raw_path);
    let original = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => return ToolOutput::error(format!("cannot read {}: {error}", path.display())),
    };
    let edited = match replace_text(&original, &old_text, &new_text, replace_all) {
        Ok(edited) => edited,
        Err(message) => return ToolOutput::error(message),
    };
    match std::fs::write(&path, edited) {
        Ok(()) => ToolOutput::ok(format!("edited {}", path.display())),
        Err(error) => ToolOutput::error(format!("cannot write {}: {error}", path.display())),
    }
}

pub fn replace_text(original: &str, old_text: &str, new_text: &str, replace_all: bool) -> Result<String, String> {
    if old_text.is_empty() {
        return Err("old_text is empty".to_string());
    }
    let match_count = original.matches(old_text).count();
    if match_count == 0 {
        return Err("old_text not found; read the file again and copy the text exactly, including whitespace".to_string());
    }
    if match_count > 1 && !replace_all {
        return Err(format!(
            "old_text matches {match_count} places; add more surrounding text to make it unique, or set replace_all"
        ));
    }
    Ok(original.replace(old_text, new_text))
}
