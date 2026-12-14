//! Turns a key name such as `f`, `Enter`, `shift+A` or `ctrl+d` into DevTools `Input.dispatchKeyEvent` steps.

use serde_json::{Value, json};

/// One DevTools call: method and parameters.
pub(crate) type Step = (&'static str, Value);

const ALT: u32 = 1;
const CTRL: u32 = 2;
const META: u32 = 4;
const SHIFT: u32 = 8;

struct Key {
    key: String,
    code: String,
    virtual_code: u32,
    text: Option<String>,
}

/// name, key, code, windows virtual key code
const NAMED: &[(&str, &str, &str, u32)] = &[
    ("enter", "Enter", "Enter", 13),
    ("return", "Enter", "Enter", 13),
    ("escape", "Escape", "Escape", 27),
    ("esc", "Escape", "Escape", 27),
    ("tab", "Tab", "Tab", 9),
    ("backspace", "Backspace", "Backspace", 8),
    ("delete", "Delete", "Delete", 46),
    ("del", "Delete", "Delete", 46),
    ("space", " ", "Space", 32),
    ("arrowup", "ArrowUp", "ArrowUp", 38),
    ("arrowdown", "ArrowDown", "ArrowDown", 40),
    ("arrowleft", "ArrowLeft", "ArrowLeft", 37),
    ("arrowright", "ArrowRight", "ArrowRight", 39),
    ("up", "ArrowUp", "ArrowUp", 38),
    ("down", "ArrowDown", "ArrowDown", 40),
    ("left", "ArrowLeft", "ArrowLeft", 37),
    ("right", "ArrowRight", "ArrowRight", 39),
    ("home", "Home", "Home", 36),
    ("end", "End", "End", 35),
    ("pageup", "PageUp", "PageUp", 33),
    ("pagedown", "PageDown", "PageDown", 34),
    ("insert", "Insert", "Insert", 45),
];

/// character, code, windows virtual key code
const PUNCTUATION: &[(char, &str, u32)] = &[
    ('-', "Minus", 189),
    ('=', "Equal", 187),
    ('[', "BracketLeft", 219),
    (']', "BracketRight", 221),
    (';', "Semicolon", 186),
    ('\'', "Quote", 222),
    (',', "Comma", 188),
    ('.', "Period", 190),
    ('/', "Slash", 191),
    ('\\', "Backslash", 220),
    ('`', "Backquote", 192),
];

fn modifier_flag(name: &str) -> Option<u32> {
    match name.trim().to_lowercase().as_str() {
        "alt" | "option" => Some(ALT),
        "ctrl" | "control" => Some(CTRL),
        "meta" | "cmd" | "command" | "win" => Some(META),
        "shift" => Some(SHIFT),
        _ => None,
    }
}

fn split_spec(spec: &str) -> (Vec<&str>, &str) {
    if let Some(before_plus) = spec.strip_suffix('+') {
        let modifiers = before_plus.trim_end_matches('+').split('+').filter(|part| !part.is_empty()).collect();
        return (modifiers, "+");
    }
    let mut parts: Vec<&str> = spec.split('+').collect();
    let token = parts.pop().unwrap_or_default();
    (parts, token)
}

fn named_key(lower: &str) -> Option<Key> {
    let (_, key, code, virtual_code) = NAMED.iter().find(|(name, ..)| *name == lower)?;
    let text = match *key {
        "Enter" => Some("\r".to_string()),
        " " => Some(" ".to_string()),
        _ => None,
    };
    Some(Key { key: key.to_string(), code: code.to_string(), virtual_code: *virtual_code, text })
}

fn function_key(lower: &str) -> Option<Key> {
    let number: u32 = lower.strip_prefix('f')?.parse().ok().filter(|number| (1..=12).contains(number))?;
    let name = format!("F{number}");
    Some(Key { key: name.clone(), code: name, virtual_code: 111 + number, text: None })
}

fn character_key(character: char, modifiers: &mut u32) -> Result<Key, String> {
    if character.is_ascii_alphabetic() {
        if character.is_ascii_uppercase() {
            *modifiers |= SHIFT;
        }
        let shown = if *modifiers & SHIFT != 0 { character.to_ascii_uppercase() } else { character.to_ascii_lowercase() };
        return Ok(Key { key: shown.to_string(), code: format!("Key{}", character.to_ascii_uppercase()), virtual_code: character.to_ascii_uppercase() as u32, text: Some(shown.to_string()) });
    }
    if character.is_ascii_digit() {
        return Ok(Key { key: character.to_string(), code: format!("Digit{character}"), virtual_code: character as u32, text: Some(character.to_string()) });
    }
    if character == '+' {
        *modifiers |= SHIFT;
        return Ok(Key { key: "+".into(), code: "Equal".into(), virtual_code: 187, text: Some("+".into()) });
    }
    match PUNCTUATION.iter().find(|(symbol, ..)| *symbol == character) {
        Some((_, code, virtual_code)) => Ok(Key { key: character.to_string(), code: code.to_string(), virtual_code: *virtual_code, text: Some(character.to_string()) }),
        None => Err(format!("unknown key {character}")),
    }
}

fn key_for(token: &str, modifiers: &mut u32) -> Result<Key, String> {
    let lower = token.to_lowercase();
    if let Some(key) = named_key(&lower).or_else(|| function_key(&lower)) {
        return Ok(key);
    }
    let mut characters = token.chars();
    match (characters.next(), characters.next()) {
        (Some(character), None) => character_key(character, modifiers),
        _ => Err(format!("unknown key {token}")),
    }
}

fn editing_commands(key: &Key, modifiers: u32) -> Vec<&'static str> {
    if modifiers & (CTRL | META) == 0 || modifiers & (ALT | SHIFT) != 0 {
        return Vec::new();
    }
    match key.code.as_str() {
        "KeyA" => vec!["selectAll"],
        "KeyC" => vec!["copy"],
        "KeyV" => vec!["paste"],
        "KeyX" => vec!["cut"],
        "KeyZ" => vec!["undo"],
        "KeyY" => vec!["redo"],
        _ => Vec::new(),
    }
}

fn key_event(kind: &str, key: &Key, modifiers: u32, text: &Option<String>, commands: &[&str]) -> Value {
    let mut event = json!({
        "type": kind, "modifiers": modifiers, "key": key.key, "code": key.code,
        "windowsVirtualKeyCode": key.virtual_code, "nativeVirtualKeyCode": key.virtual_code,
    });
    if let Some(text) = text {
        event["text"] = json!(text);
        event["unmodifiedText"] = json!(text);
    }
    if !commands.is_empty() {
        event["commands"] = json!(commands);
    }
    event
}

/// Key down then key up for `spec` (`modifier+modifier+key`). Err when the key name is not known.
pub(crate) fn key_steps(spec: &str) -> Result<Vec<Step>, String> {
    let (modifier_names, token) = split_spec(spec.trim());
    let mut modifiers = 0;
    for name in modifier_names {
        modifiers |= modifier_flag(name).ok_or_else(|| format!("unknown modifier {name}"))?;
    }
    let key = key_for(token, &mut modifiers)?;
    let text = key.text.clone().filter(|_| modifiers & (ALT | CTRL | META) == 0);
    let commands = editing_commands(&key, modifiers);
    let down_kind = if text.is_some() { "keyDown" } else { "rawKeyDown" };
    Ok(vec![
        ("Input.dispatchKeyEvent", key_event(down_kind, &key, modifiers, &text, &commands)),
        ("Input.dispatchKeyEvent", key_event("keyUp", &key, modifiers, &None, &[])),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_letter_types_text() {
        let steps = key_steps("f").unwrap();
        assert_eq!(steps[0].1["text"], "f");
        assert_eq!(steps[0].1["code"], "KeyF");
        assert_eq!(steps[0].1["type"], "keyDown");
    }

    #[test]
    fn capital_letter_adds_shift() {
        let steps = key_steps("A").unwrap();
        assert_eq!(steps[0].1["modifiers"], SHIFT);
        assert_eq!(steps[0].1["key"], "A");
    }

    #[test]
    fn control_shortcut_has_no_text_and_paste_command() {
        let steps = key_steps("ctrl+v").unwrap();
        assert_eq!(steps[0].1["modifiers"], CTRL);
        assert!(steps[0].1.get("text").is_none());
        assert_eq!(steps[0].1["commands"][0], "paste");
        assert_eq!(steps[0].1["type"], "rawKeyDown");
    }

    #[test]
    fn named_and_function_keys() {
        assert_eq!(key_steps("Enter").unwrap()[0].1["windowsVirtualKeyCode"], 13);
        assert_eq!(key_steps("F5").unwrap()[0].1["windowsVirtualKeyCode"], 116);
        assert_eq!(key_steps("shift+ArrowDown").unwrap()[0].1["modifiers"], SHIFT);
        assert!(key_steps("ctrl++").is_ok());
        assert!(key_steps("Nonsense").is_err());
    }
}
