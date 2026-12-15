// Mirai's own code; the modifier and key rules follow rscode's parse_keybinding (keybindings.rs).
//! VS Code key text ("ctrl+shift+p", "ctrl+k ctrl+s") to GPUI key text ("ctrl-shift-p", "ctrl-k ctrl-s") and back.

use crate::context_key::Os;

/// VS Code key names GPUI spells the same way.
const SAME_NAMES: &[&str] = &[
    "escape", "enter", "tab", "space", "backspace", "delete", "insert", "home", "end", "pageup", "pagedown", "up", "down", "left", "right",
];

/// Punctuation VS Code writes as the character (US layout), which GPUI also takes as the key.
const PUNCTUATION: &[&str] = &[";", "=", ",", "-", ".", "/", "`", "[", "\\", "]", "'"];

/// VS Code's other names for keys (`oem_*` and spelled-out names) and the GPUI key for each.
const ALIASES: &[(&str, &str)] = &[
    ("esc", "escape"),
    ("return", "enter"),
    ("pgup", "pageup"),
    ("pgdn", "pagedown"),
    ("ins", "insert"),
    ("del", "delete"),
    ("uparrow", "up"),
    ("downarrow", "down"),
    ("leftarrow", "left"),
    ("rightarrow", "right"),
    ("oem_1", ";"),
    ("oem_plus", "="),
    ("oem_comma", ","),
    ("oem_minus", "-"),
    ("oem_period", "."),
    ("oem_2", "/"),
    ("oem_3", "`"),
    ("oem_4", "["),
    ("oem_5", "\\"),
    ("oem_6", "]"),
    ("oem_7", "'"),
];

/// The GPUI key text of a VS Code keybinding; None when GPUI can't express it (scan codes like "[KeyA]", numpad keys).
pub fn vscode_to_gpui(text: &str) -> Option<String> {
    let chords: Vec<String> = text.split_whitespace().map(chord_to_gpui).collect::<Option<_>>()?;
    (!chords.is_empty()).then(|| chords.join(" "))
}

fn chord_to_gpui(chord: &str) -> Option<String> {
    let mut rest = chord.to_lowercase();
    let mut modifiers: Vec<&str> = Vec::new();
    loop {
        let found = ["ctrl", "shift", "alt", "meta", "win", "cmd"].into_iter().find(|name| rest.strip_prefix(name).is_some_and(|after| after.len() > 1 && (after.starts_with('+') || after.starts_with('-'))));
        let Some(name) = found else { break };
        let gpui = match name {
            "ctrl" => "ctrl",
            "shift" => "shift",
            "alt" => "alt",
            _ => platform_name(Os::current()),
        };
        if !modifiers.contains(&gpui) {
            modifiers.push(gpui);
        }
        rest = rest[name.len() + 1..].to_string();
    }
    let key = key_to_gpui(&rest)?;
    let order = ["ctrl", "alt", "shift", "win", "cmd"];
    modifiers.sort_by_key(|name| order.iter().position(|ordered| ordered == name));
    let mut parts: Vec<&str> = modifiers;
    parts.push(&key);
    Some(parts.join("-"))
}

fn key_to_gpui(key: &str) -> Option<String> {
    if key.starts_with('[') {
        return None;
    }
    if let Some((_, gpui)) = ALIASES.iter().find(|(name, _)| *name == key) {
        return Some(gpui.to_string());
    }
    if SAME_NAMES.contains(&key) || PUNCTUATION.contains(&key) {
        return Some(key.to_string());
    }
    if let Some(number) = key.strip_prefix('f').and_then(|number| number.parse::<u8>().ok()) {
        return (1..=24).contains(&number).then(|| key.to_string());
    }
    let mut chars = key.chars();
    match (chars.next(), chars.next()) {
        (Some(ch), None) if ch.is_ascii_alphanumeric() => Some(ch.to_string()),
        _ => None,
    }
}

/// GPUI's name for the platform key on `os`: "cmd" on macOS, "win" elsewhere.
pub fn platform_name(os: Os) -> &'static str {
    if os == Os::Macintosh { "cmd" } else { "win" }
}

/// VS Code key text for GPUI key text, for writing keybindings.json. Each chord's modifiers and key are joined
/// with '+'; GPUI's "ctrl--" (control and minus) becomes "ctrl+-".
pub fn gpui_to_vscode(text: &str) -> String {
    text.split_whitespace()
        .map(|chord| {
            let (modifiers, key) = split_gpui_chord(chord);
            let mut parts: Vec<String> = modifiers.iter().map(|name| if *name == "super" { "win".to_string() } else { name.to_string() }).collect();
            parts.push(key.to_string());
            parts.join("+")
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn split_gpui_chord(chord: &str) -> (Vec<&str>, &str) {
    if let Some(prefix) = chord.strip_suffix("--") {
        let modifiers = if prefix.is_empty() { Vec::new() } else { prefix.split('-').collect() };
        return (modifiers, "-");
    }
    if chord == "-" {
        return (Vec::new(), "-");
    }
    let mut parts: Vec<&str> = chord.split('-').collect();
    let key = parts.pop().unwrap_or_default();
    (parts, key)
}

/// A label for menus and the shortcuts list: "Ctrl+Shift+P", chords separated by a space.
pub fn label(gpui_text: &str) -> String {
    gpui_text
        .split_whitespace()
        .map(|chord| {
            let (modifiers, key) = split_gpui_chord(chord);
            let mut parts: Vec<String> = modifiers.iter().map(|name| title(name)).collect();
            parts.push(key_label(key));
            parts.join("+")
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn title(name: &str) -> String {
    match name {
        "ctrl" => "Ctrl".into(),
        "alt" => "Alt".into(),
        "shift" => "Shift".into(),
        "win" | "super" => "Win".into(),
        "cmd" => "Cmd".into(),
        other => other.to_string(),
    }
}

fn key_label(key: &str) -> String {
    match key {
        "pageup" => "PageUp".into(),
        "pagedown" => "PageDown".into(),
        "up" => "UpArrow".into(),
        "down" => "DownArrow".into(),
        "left" => "LeftArrow".into(),
        "right" => "RightArrow".into(),
        _ if key.len() == 1 => key.to_uppercase(),
        _ => {
            let mut chars = key.chars();
            chars.next().map(|first| first.to_uppercase().chain(chars).collect()).unwrap_or_default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_chords_convert() {
        assert_eq!(vscode_to_gpui("ctrl+shift+p").as_deref(), Some("ctrl-shift-p"));
        assert_eq!(vscode_to_gpui("Shift+Alt+F").as_deref(), Some("alt-shift-f"));
        assert_eq!(vscode_to_gpui("f12").as_deref(), Some("f12"));
        assert_eq!(vscode_to_gpui("ctrl+.").as_deref(), Some("ctrl-."));
        assert_eq!(vscode_to_gpui("ctrl+-").as_deref(), Some("ctrl--"));
        assert_eq!(vscode_to_gpui("ctrl+oem_comma").as_deref(), Some("ctrl-,"));
        assert_eq!(vscode_to_gpui("escape").as_deref(), Some("escape"));
    }

    #[test]
    fn chords_convert() {
        assert_eq!(vscode_to_gpui("ctrl+k ctrl+s").as_deref(), Some("ctrl-k ctrl-s"));
    }

    #[test]
    fn the_platform_key_uses_gpui_spelling() {
        let expected = format!("{}-p", platform_name(Os::current()));
        assert_eq!(vscode_to_gpui("meta+p"), Some(expected.clone()));
        assert_eq!(vscode_to_gpui("win+p"), Some(expected.clone()));
        assert_eq!(vscode_to_gpui("cmd+p"), Some(expected));
    }

    #[test]
    fn keys_gpui_cannot_express_are_none() {
        assert_eq!(vscode_to_gpui("ctrl+[KeyA]"), None);
        assert_eq!(vscode_to_gpui("numpad1"), None);
        assert_eq!(vscode_to_gpui(""), None);
        assert_eq!(vscode_to_gpui("f25"), None);
    }

    #[test]
    fn gpui_text_goes_back_to_vscode_text() {
        assert_eq!(gpui_to_vscode("ctrl-shift-p"), "ctrl+shift+p");
        assert_eq!(gpui_to_vscode("ctrl-k ctrl-s"), "ctrl+k ctrl+s");
        assert_eq!(gpui_to_vscode("ctrl--"), "ctrl+-");
        for text in ["ctrl+shift+p", "alt+enter", "ctrl+k ctrl+s", "ctrl+-", "shift+f12"] {
            assert_eq!(vscode_to_gpui(&gpui_to_vscode(&vscode_to_gpui(text).unwrap())), vscode_to_gpui(text));
        }
    }

    #[test]
    fn labels_read_like_vscode() {
        assert_eq!(label("ctrl-shift-p"), "Ctrl+Shift+P");
        assert_eq!(label("ctrl-k ctrl-s"), "Ctrl+K Ctrl+S");
        assert_eq!(label("shift-f12"), "Shift+F12");
        assert_eq!(label("ctrl--"), "Ctrl+-");
    }
}
