//! `.vscode/launch.json` reading (JSONC: comments and trailing commas) and default configurations.

use std::fs;
use std::io;
use std::path::Path;

use serde_json::{Value, json};
use vscode_debug::launch::Launch;

/// Reads the project's launch.json, with default configurations when there is none.
pub fn load(project_root: &Path) -> Result<Launch, String> {
    let path = project_root.join(".vscode").join("launch.json");
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(default_launch()),
        Err(error) => return Err(format!("Couldn't read {}: {error}", path.display())),
    };
    let value = parse_jsonc(&text)?;
    let launch = Launch::from_section(Some(&value));
    if launch.configurations.is_empty() && launch.compounds.is_empty() {
        return Ok(default_launch());
    }
    Ok(launch)
}

/// The two configurations Mirai offers when a project has no launch.json.
pub fn default_configs() -> Vec<Value> {
    vec![
        json!({
            "name": "Listen for Xdebug",
            "type": "php",
            "request": "launch",
            "port": 9003,
        }),
        json!({
            "name": "Launch current file",
            "type": "node",
            "request": "launch",
            "program": "${file}",
            "cwd": "${workspaceFolder}",
        }),
    ]
}

pub fn default_launch() -> Launch {
    Launch::from_section(Some(&json!({ "version": "0.2.0", "configurations": default_configs() })))
}

/// Parses JSON with `//`, `/* */` comments and trailing commas.
pub fn parse_jsonc(text: &str) -> Result<Value, String> {
    let stripped = strip_comments(text);
    let cleaned = strip_trailing_commas(&stripped);
    serde_json::from_str(&cleaned).map_err(|error| format!("Invalid launch.json: {error}"))
}

fn strip_comments(text: &str) -> String {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut index = 0;
    let mut in_string = false;
    let mut escaped = false;
    while index < chars.len() {
        let current = chars[index];
        if in_string {
            out.push(current);
            if escaped {
                escaped = false;
            } else if current == '\\' {
                escaped = true;
            } else if current == '"' {
                in_string = false;
            }
            index += 1;
        } else if current == '"' {
            in_string = true;
            out.push(current);
            index += 1;
        } else if current == '/' && chars.get(index + 1) == Some(&'/') {
            index += 2;
            while index < chars.len() && chars[index] != '\n' {
                index += 1;
            }
        } else if current == '/' && chars.get(index + 1) == Some(&'*') {
            index += 2;
            while index + 1 < chars.len() && !(chars[index] == '*' && chars[index + 1] == '/') {
                index += 1;
            }
            index = (index + 2).min(chars.len());
            out.push(' ');
        } else {
            out.push(current);
            index += 1;
        }
    }
    out
}

fn strip_trailing_commas(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut index = 0;
    let mut in_string = false;
    let mut escaped = false;
    while index < chars.len() {
        let current = chars[index];
        if in_string {
            out.push(current);
            if escaped {
                escaped = false;
            } else if current == '\\' {
                escaped = true;
            } else if current == '"' {
                in_string = false;
            }
            index += 1;
            continue;
        }
        if current == '"' {
            in_string = true;
            out.push(current);
            index += 1;
            continue;
        }
        if current == ',' {
            let mut next = index + 1;
            while next < chars.len() && chars[next].is_whitespace() {
                next += 1;
            }
            if matches!(chars.get(next), Some('}') | Some(']')) {
                index += 1;
                continue;
            }
        }
        out.push(current);
        index += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn temp_root(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("mirai-configs-{name}-{}", vscode_debug::model::generate_uuid()));
        fs::create_dir_all(&root).unwrap();
        root
    }

    #[test]
    fn parses_comments_and_trailing_commas() {
        let text = "\u{feff}{\n // line\n \"version\": \"0.2.0\",\n \"configurations\": [\n  { \"name\": \"a // b\", \"type\": \"node\", /* block */ \"request\": \"launch\", },\n ],\n}";
        let value = parse_jsonc(text).unwrap();
        assert_eq!(value["configurations"][0]["name"], "a // b");
        assert_eq!(value["configurations"][0]["type"], "node");
        assert_eq!(value["configurations"][0]["request"], "launch");
    }

    #[test]
    fn missing_file_gets_defaults() {
        let root = temp_root("missing");
        let launch = load(&root).unwrap();
        assert_eq!(launch.configurations.len(), 2);
        assert_eq!(launch.configurations[0]["name"], "Listen for Xdebug");
        assert_eq!(launch.configurations[0]["type"], "php");
        assert_eq!(launch.configurations[0]["port"], 9003);
        assert_eq!(launch.configurations[1]["name"], "Launch current file");
        assert_eq!(launch.configurations[1]["type"], "node");
        assert_eq!(launch.configurations[1]["program"], "${file}");
        fs::remove_dir_all(root).ok();
    }

    #[test]
    fn reads_project_file() {
        let root = temp_root("file");
        fs::create_dir_all(root.join(".vscode")).unwrap();
        fs::write(root.join(".vscode").join("launch.json"), r#"{ // c
            "version": "0.2.0",
            "configurations": [{ "name": "Only", "type": "pwa-node", "request": "launch", },],
        }"#).unwrap();
        let launch = load(&root).unwrap();
        assert_eq!(launch.configurations.len(), 1);
        assert_eq!(launch.configurations[0]["name"], "Only");
        assert!(parse_jsonc("{ \"a\": }").is_err());
        fs::remove_dir_all(root).ok();
    }
}
