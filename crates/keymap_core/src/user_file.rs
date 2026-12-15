// Mirai's own code; the entry rules follow rscode's user_keybindings and rule_item (keybindings.rs).
//! Reading keybindings.json: a JSON array of `{ key, command, when, args }` that may hold comments and trailing commas.

use serde_json::Value;

/// One entry of the user's keybindings.json.
#[derive(Clone, Debug, PartialEq)]
pub struct UserBinding {
    /// The key as written, in VS Code's form ("ctrl+shift+p"); may be empty on a removal.
    pub key: String,
    /// The command without a leading '-'.
    pub command: String,
    /// The entry was "-command": it takes a default away.
    pub remove: bool,
    pub when: Option<String>,
    pub args: Option<Value>,
}

/// The entries of keybindings.json text, and a line for each entry that was skipped.
pub fn read_user_file(text: &str) -> (Vec<UserBinding>, Vec<String>) {
    let mut problems = Vec::new();
    let cleaned = strip_jsonc(text);
    if cleaned.trim().is_empty() {
        return (Vec::new(), problems);
    }
    let entries = match serde_json::from_str::<Value>(&cleaned) {
        Ok(Value::Array(entries)) => entries,
        Ok(_) => {
            problems.push("keybindings.json should hold a list: [ { \"key\": ..., \"command\": ... } ]".into());
            return (Vec::new(), problems);
        }
        Err(error) => {
            problems.push(format!("keybindings.json could not be read: {error}"));
            return (Vec::new(), problems);
        }
    };
    let mut bindings = Vec::new();
    for (index, entry) in entries.iter().enumerate() {
        match entry_binding(entry) {
            Ok(binding) => bindings.push(binding),
            Err(reason) => problems.push(format!("entry {}: {reason}", index + 1)),
        }
    }
    (bindings, problems)
}

fn entry_binding(entry: &Value) -> Result<UserBinding, String> {
    let Value::Object(fields) = entry else { return Err("not an object".into()) };
    let command = match fields.get("command") {
        Some(Value::String(command)) if !command.trim().is_empty() && command.trim() != "-" => command.trim(),
        Some(_) => return Err("\"command\" should be a command id".into()),
        None => return Err("no \"command\"".into()),
    };
    let (remove, command) = match command.strip_prefix('-') {
        Some(rest) => (true, rest.to_string()),
        None => (false, command.to_string()),
    };
    let key = match fields.get("key") {
        Some(Value::String(key)) => key.trim().to_string(),
        Some(_) => return Err("\"key\" should be text like \"ctrl+shift+p\"".into()),
        None if remove => String::new(),
        None => return Err("no \"key\"".into()),
    };
    if key.is_empty() && !remove {
        return Err("\"key\" is empty".into());
    }
    let when = match fields.get("when") {
        Some(Value::String(when)) if !when.trim().is_empty() => Some(when.trim().to_string()),
        Some(Value::String(_)) | None | Some(Value::Null) => None,
        Some(_) => return Err("\"when\" should be text".into()),
    };
    Ok(UserBinding { key, command, remove, when, args: fields.get("args").cloned() })
}

/// JSON text with `//` and `/* */` comments and trailing commas removed; strings stay as they are.
pub fn strip_jsonc(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut index = 0;
    while index < chars.len() {
        let ch = chars[index];
        match ch {
            '"' => {
                out.push(ch);
                index += 1;
                while index < chars.len() {
                    out.push(chars[index]);
                    if chars[index] == '\\' && index + 1 < chars.len() {
                        out.push(chars[index + 1]);
                        index += 2;
                        continue;
                    }
                    index += 1;
                    if chars[index - 1] == '"' {
                        break;
                    }
                }
            }
            '/' if chars.get(index + 1) == Some(&'/') => {
                while index < chars.len() && chars[index] != '\n' {
                    index += 1;
                }
            }
            '/' if chars.get(index + 1) == Some(&'*') => {
                index += 2;
                while index < chars.len() && !(chars[index] == '*' && chars.get(index + 1) == Some(&'/')) {
                    index += 1;
                }
                index += 2;
                out.push(' ');
            }
            ',' => {
                let next = chars[index + 1..].iter().position(|ch| !ch.is_whitespace()).map(|offset| index + 1 + offset);
                let next_is_close = next.is_some_and(|next| chars[next] == ']' || chars[next] == '}');
                let next_is_comment = next.is_some_and(|next| chars[next] == '/' && matches!(chars.get(next + 1), Some('/') | Some('*')));
                if next_is_comment {
                    // Look past the comment: strip it first, then decide on the comma.
                    let rest: String = strip_jsonc(&chars[index + 1..].iter().collect::<String>());
                    if !rest.trim_start().starts_with([']', '}']) {
                        out.push(',');
                    }
                    out.push_str(&rest);
                    return out;
                }
                if !next_is_close {
                    out.push(',');
                }
                index += 1;
            }
            _ => {
                out.push(ch);
                index += 1;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn comments_and_trailing_commas_are_fine() {
        let text = r#"// Place your key bindings in this file
[
    /* save */ { "key": "ctrl+s", "command": "mirai.saveFile", },
    { "key": "ctrl+k ctrl+s", "command": "workbench.action.openGlobalKeybindings", "when": "editorTextFocus" }, // trailing
]"#;
        let (bindings, problems) = read_user_file(text);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(bindings.len(), 2);
        assert_eq!(bindings[1].when.as_deref(), Some("editorTextFocus"));
    }

    #[test]
    fn strings_keep_their_slashes_and_commas() {
        let (bindings, _) = read_user_file(r#"[{ "key": "ctrl+/", "command": "a", "args": { "text": "//, not a comment */" } }]"#);
        assert_eq!(bindings[0].key, "ctrl+/");
        assert_eq!(bindings[0].args, Some(json!({ "text": "//, not a comment */" })));
    }

    #[test]
    fn a_minus_command_is_a_removal() {
        let (bindings, _) = read_user_file(r#"[{ "key": "ctrl+n", "command": "-mirai.newThread" }, { "command": "-mirai.goToLine" }]"#);
        assert!(bindings[0].remove && bindings[0].command == "mirai.newThread");
        assert!(bindings[1].remove && bindings[1].key.is_empty());
    }

    #[test]
    fn bad_entries_are_skipped_and_named() {
        let (bindings, problems) = read_user_file(r#"[{ "key": "ctrl+s" }, 3, { "key": "", "command": "a" }, { "key": "f5", "command": "b" }]"#);
        assert_eq!(bindings.len(), 1);
        assert_eq!(problems, ["entry 1: no \"command\"", "entry 2: not an object", "entry 3: \"key\" is empty"]);
    }

    #[test]
    fn an_empty_file_has_nothing_and_a_broken_one_says_so() {
        assert_eq!(read_user_file("  // nothing yet\n"), (Vec::new(), Vec::new()));
        let (bindings, problems) = read_user_file("[ { ");
        assert!(bindings.is_empty());
        assert_eq!(problems.len(), 1);
    }
}
