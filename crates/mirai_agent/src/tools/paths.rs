use std::path::{Path, PathBuf};

use serde_json::Value;

use super::context::ToolOutput;

pub fn resolve_path(cwd: &Path, raw_path: &str) -> PathBuf {
    let path = Path::new(raw_path);
    if path.is_absolute() { path.to_path_buf() } else { cwd.join(path) }
}

pub fn required_string(args: &Value, key: &str) -> Result<String, ToolOutput> {
    match args.get(key).and_then(Value::as_str) {
        Some(text) => Ok(text.to_string()),
        None => Err(ToolOutput::error(format!("missing string argument '{key}'"))),
    }
}

pub fn optional_string(args: &Value, key: &str) -> Option<String> {
    args.get(key).and_then(Value::as_str).map(str::to_string)
}

pub fn optional_usize(args: &Value, key: &str) -> Option<usize> {
    args.get(key).and_then(Value::as_u64).and_then(|number| usize::try_from(number).ok())
}

pub fn optional_bool(args: &Value, key: &str) -> bool {
    args.get(key).and_then(Value::as_bool).unwrap_or(false)
}

pub fn display_relative(cwd: &Path, path: &Path) -> String {
    let shown = path.strip_prefix(cwd).unwrap_or(path);
    shown.to_string_lossy().replace('\\', "/")
}

pub fn cut_to_char_boundary(text: &str, max_bytes: usize) -> &str {
    if text.len() <= max_bytes {
        return text;
    }
    let mut end = max_bytes;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}
