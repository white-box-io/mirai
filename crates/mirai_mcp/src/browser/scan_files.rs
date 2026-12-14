//! `browser_scan` kit files: writes tokens.css, tokens.json and components.json when `kit_dir` is given.

use std::path::Path;

use serde_json::{Value, json};

fn write_file(folder: &Path, name: &str, contents: &str) -> Result<String, String> {
    let path = folder.join(name);
    std::fs::write(&path, contents).map_err(|error| format!("cannot write {}: {error}", path.display()))?;
    Ok(path.display().to_string())
}

fn write_kit(folder: &Path, report: &Value) -> Result<Vec<String>, String> {
    std::fs::create_dir_all(folder).map_err(|error| format!("cannot create {}: {error}", folder.display()))?;
    let css = report.get("tokensCss").and_then(Value::as_str).unwrap_or_default();
    let tokens = serde_json::to_string_pretty(&report["tokens"]).unwrap_or_default();
    let components = serde_json::to_string_pretty(&report["components"]).unwrap_or_default();
    Ok(vec![write_file(folder, "tokens.css", css)?, write_file(folder, "tokens.json", &tokens)?, write_file(folder, "components.json", &components)?])
}

/// Writes the kit files and, when that worked, replaces the bulky kit in the answer with their paths.
pub fn save_kit(kit_dir: &str, mut report: Value) -> Value {
    if kit_dir.trim().is_empty() || report.get("error").is_some() {
        return report;
    }
    match write_kit(Path::new(kit_dir.trim()), &report) {
        Ok(files) => {
            let colors = report["tokens"]["colors"].as_array().map_or(0, Vec::len);
            report["kitFiles"] = json!(files);
            report["tokens"] = json!({ "colors": colors, "note": "full tokens are in tokens.json" });
            report["components"] = json!("see components.json");
        }
        Err(error) => report["kitError"] = json!(error),
    }
    report
}
