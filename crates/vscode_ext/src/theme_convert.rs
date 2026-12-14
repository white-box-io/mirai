//! Turns a VS Code colour theme into the theme registry format Mirai loads (`mode`, `colors`, `highlight`).
//! Workbench colours map onto Mirai's UI keys; `tokenColors` map onto the highlight names Mirai's
//! syntax highlighting uses, so the theme colours tree-sitter and TextMate highlighting alike.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde_json::{Map, Value, json};

use crate::jsonc::parse_jsonc;

/// Deepest `include` chain followed.
const MAX_INCLUDE_DEPTH: usize = 5;

/// Registry key ← VS Code workbench keys, first found wins.
const COLOR_MAP: &[(&str, &[&str])] = &[
    ("background", &["editor.background"]),
    ("foreground", &["editor.foreground", "foreground"]),
    ("border", &["panel.border", "editorGroup.border", "contrastBorder"]),
    ("input.border", &["input.border", "panel.border"]),
    ("ring", &["focusBorder"]),
    ("muted.background", &["editorWidget.background", "sideBar.background"]),
    ("muted.foreground", &["descriptionForeground", "disabledForeground"]),
    ("secondary.background", &["button.secondaryBackground", "editorWidget.background"]),
    ("secondary.foreground", &["button.secondaryForeground", "foreground"]),
    ("accent.background", &["list.hoverBackground"]),
    ("accent.foreground", &["list.hoverForeground", "foreground"]),
    ("popover.background", &["editorHoverWidget.background", "editorWidget.background"]),
    ("popover.foreground", &["editorHoverWidget.foreground", "foreground"]),
    ("primary.background", &["button.background", "focusBorder"]),
    ("primary.foreground", &["button.foreground"]),
    ("list.hover.background", &["list.hoverBackground"]),
    ("list.active.background", &["list.activeSelectionBackground"]),
    ("list.active.border", &["list.focusOutline", "focusBorder"]),
    ("sidebar.background", &["sideBar.background"]),
    ("sidebar.foreground", &["sideBar.foreground", "foreground"]),
    ("sidebar.border", &["sideBar.border", "panel.border"]),
    ("title_bar.background", &["titleBar.activeBackground"]),
    ("title_bar.border", &["titleBar.border"]),
    ("status_bar.background", &["statusBar.background"]),
    ("status_bar.border", &["statusBar.border"]),
    ("tab_bar.background", &["editorGroupHeader.tabsBackground"]),
    ("tab.background", &["tab.inactiveBackground"]),
    ("tab.active.background", &["tab.activeBackground"]),
    ("tab.foreground", &["tab.inactiveForeground"]),
    ("tab.active.foreground", &["tab.activeForeground"]),
    ("scrollbar.thumb.background", &["scrollbarSlider.background"]),
    ("scrollbar.thumb.hover.background", &["scrollbarSlider.hoverBackground"]),
    ("link", &["textLink.foreground"]),
    ("link.hover", &["textLink.activeForeground"]),
    ("danger.background", &["errorForeground", "editorError.foreground"]),
    ("warning.background", &["editorWarning.foreground"]),
    ("info.background", &["editorInfo.foreground"]),
    ("success.background", &["gitDecoration.addedResourceForeground"]),
    ("selection.background", &["editor.selectionBackground"]),
    ("base.red", &["terminal.ansiRed"]),
    ("base.green", &["terminal.ansiGreen"]),
    ("base.blue", &["terminal.ansiBlue"]),
    ("base.yellow", &["terminal.ansiYellow"]),
    ("base.magenta", &["terminal.ansiMagenta"]),
    ("base.cyan", &["terminal.ansiCyan"]),
];

/// Editor keys of the `highlight` section ← VS Code workbench keys.
const EDITOR_MAP: &[(&str, &str)] = &[
    ("editor.background", "editor.background"),
    ("editor.foreground", "editor.foreground"),
    ("editor.active_line.background", "editor.lineHighlightBackground"),
    ("editor.line_number", "editorLineNumber.foreground"),
    ("editor.active_line_number", "editorLineNumber.activeForeground"),
];

/// Mirai highlight name ← typical TextMate scopes, most typical first. The first scope a theme colours wins.
const SYNTAX_MAP: &[(&str, &[&str])] = &[
    ("attribute", &["entity.other.attribute-name"]),
    ("boolean", &["constant.language.boolean", "constant.language"]),
    ("comment", &["comment.line", "comment"]),
    ("comment.doc", &["comment.block.documentation", "comment.block", "comment"]),
    ("constant", &["variable.other.constant", "constant.other", "constant", "support.constant"]),
    ("constructor", &["entity.name.function.constructor", "entity.name.class", "entity.name.type.class"]),
    ("embedded", &["meta.embedded", "source"]),
    ("emphasis", &["markup.italic"]),
    ("emphasis.strong", &["markup.bold"]),
    ("enum", &["entity.name.type.enum", "entity.name.type"]),
    ("function", &["entity.name.function", "support.function", "meta.function-call"]),
    ("keyword", &["keyword.control", "keyword", "storage.modifier"]),
    ("link_text", &["string.other.link", "markup.underline.link"]),
    ("link_uri", &["markup.underline.link"]),
    ("number", &["constant.numeric"]),
    ("operator", &["keyword.operator"]),
    ("preproc", &["meta.preprocessor", "keyword.control.directive"]),
    ("property", &["variable.other.property", "variable.other.object.property", "support.type.property-name", "meta.object-literal.key"]),
    ("punctuation", &["punctuation"]),
    ("punctuation.bracket", &["punctuation.section", "meta.brace", "punctuation"]),
    ("punctuation.delimiter", &["punctuation.separator", "punctuation.terminator", "punctuation"]),
    ("string", &["string.quoted", "string"]),
    ("string.escape", &["constant.character.escape"]),
    ("string.regex", &["string.regexp"]),
    ("string.special", &["string.other", "string"]),
    ("tag", &["entity.name.tag"]),
    ("title", &["markup.heading", "entity.name.section"]),
    ("type", &["entity.name.type", "support.type", "storage.type"]),
    ("variable", &["variable.other", "variable"]),
    ("variable.special", &["variable.language"]),
];

/// The theme at `path` (and the themes it includes) in the registry's format.
pub fn convert_theme(path: &Path, label: &str, ui_theme: &str) -> Result<Value> {
    let (colors, token_rules) = read_with_includes(path, 0, &mut Vec::new())?;
    let dark = !matches!(ui_theme, "vs" | "hc-light");
    let rules = parse_rules(&token_rules);

    let mut registry_colors = Map::new();
    for (registry_key, vscode_keys) in COLOR_MAP {
        if let Some(color) = vscode_keys.iter().find_map(|key| colors.get(*key).and_then(Value::as_str).and_then(normalize_color)) {
            registry_colors.insert((*registry_key).into(), Value::from(color));
        }
    }
    if let Some(primary) = registry_colors.get("primary.background").and_then(Value::as_str).map(str::to_string)
        && !registry_colors.contains_key("primary.foreground")
    {
        registry_colors.insert("primary.foreground".into(), Value::from(readable_text_on(&primary)));
    }

    let mut highlight = Map::new();
    for (key, vscode_key) in EDITOR_MAP {
        if let Some(color) = colors.get(*vscode_key).and_then(Value::as_str).and_then(normalize_color) {
            highlight.insert((*key).into(), Value::from(color));
        }
    }
    let mut syntax = Map::new();
    for (name, scopes) in SYNTAX_MAP {
        if let Some(style) = scopes.iter().find_map(|scope| best_rule(&rules, scope)) {
            syntax.insert((*name).into(), style.clone());
        }
    }
    highlight.insert("syntax".into(), Value::Object(syntax));

    Ok(json!({ "name": label, "mode": if dark { "dark" } else { "light" }, "colors": registry_colors, "highlight": highlight }))
}

/// Workbench colours and token rules, parents first so the child's entries override them.
fn read_with_includes(path: &Path, depth: usize, seen: &mut Vec<PathBuf>) -> Result<(Map<String, Value>, Vec<Value>)> {
    if depth > MAX_INCLUDE_DEPTH {
        bail!("theme includes go deeper than {MAX_INCLUDE_DEPTH} files");
    }
    if seen.iter().any(|known| known == path) {
        bail!("theme {} includes itself", path.display());
    }
    seen.push(path.to_path_buf());
    let text = std::fs::read_to_string(path).with_context(|| format!("reading theme {}", path.display()))?;
    let theme = parse_jsonc(&text).with_context(|| format!("theme {} is not valid JSON", path.display()))?;
    let folder = path.parent().unwrap_or(Path::new("."));

    let (mut colors, mut rules) = match theme.get("include").and_then(Value::as_str) {
        Some(include) => read_with_includes(&sibling(folder, include)?, depth + 1, seen)?,
        None => (Map::new(), Vec::new()),
    };
    if let Some(own) = theme.get("colors").and_then(Value::as_object) {
        colors.extend(own.iter().map(|(key, value)| (key.clone(), value.clone())));
    }
    match theme.get("tokenColors") {
        Some(Value::Array(own)) => rules.extend(own.iter().cloned()),
        Some(Value::String(file)) if file.ends_with(".json") => {
            let text = std::fs::read_to_string(sibling(folder, file)?).context("reading the theme's tokenColors file")?;
            if let Some(own) = parse_jsonc(&text)?.as_array() {
                rules.extend(own.iter().cloned());
            }
        }
        // A .tmTheme plist: only the workbench colours are used.
        _ => {}
    }
    Ok((colors, rules))
}

/// A file next to the theme; it may not leave the extension through absolute paths.
fn sibling(folder: &Path, relative: &str) -> Result<PathBuf> {
    let relative = relative.replace('\\', "/");
    if Path::new(&relative).is_absolute() || relative.contains(':') {
        bail!("theme refers to {relative}, which is not a relative path");
    }
    Ok(folder.join(relative))
}

/// One `tokenColors` entry: the scopes it names and the style it gives them.
struct Rule {
    scopes: Vec<String>,
    style: Value,
}

fn parse_rules(token_rules: &[Value]) -> Vec<Rule> {
    token_rules
        .iter()
        .filter_map(|rule| {
            let settings = rule.get("settings")?;
            let style = style_of(settings)?;
            let scopes: Vec<String> = match rule.get("scope") {
                Some(Value::String(text)) => text.split(',').map(|scope| scope.trim().to_string()).collect(),
                Some(Value::Array(items)) => items.iter().filter_map(Value::as_str).map(|scope| scope.trim().to_string()).collect(),
                _ => return None,
            };
            // Descendant selectors ("a b") need the scope stack; one representative scope cannot answer them.
            let scopes = scopes.into_iter().filter(|scope| !scope.is_empty() && !scope.contains(' ')).collect::<Vec<_>>();
            (!scopes.is_empty()).then_some(Rule { scopes, style })
        })
        .collect()
}

fn style_of(settings: &Value) -> Option<Value> {
    let mut style = Map::new();
    if let Some(color) = settings.get("foreground").and_then(Value::as_str).and_then(normalize_color) {
        style.insert("color".into(), Value::from(color));
    }
    let font_style = settings.get("fontStyle").and_then(Value::as_str).unwrap_or_default();
    if font_style.split_whitespace().any(|part| part == "italic") {
        style.insert("font_style".into(), Value::from("italic"));
    }
    if font_style.split_whitespace().any(|part| part == "bold") {
        style.insert("font_weight".into(), Value::from(700));
    }
    (!style.is_empty()).then_some(Value::Object(style))
}

/// The style of the rule whose selector matches `scope` most closely; a later rule wins a tie.
fn best_rule<'a>(rules: &'a [Rule], scope: &str) -> Option<&'a Value> {
    let mut best: Option<(usize, &Value)> = None;
    for rule in rules {
        for selector in &rule.scopes {
            let matches = scope == selector || scope.strip_prefix(selector.as_str()).is_some_and(|rest| rest.starts_with('.'));
            let score = selector.split('.').count();
            if matches && best.is_none_or(|(best_score, _)| score >= best_score) {
                best = Some((score, &rule.style));
            }
        }
    }
    best.map(|(_, style)| style)
}

/// `#rgb`, `#rgba`, `#rrggbb` or `#rrggbbaa` as `#rrggbb` or `#rrggbbaa`.
fn normalize_color(text: &str) -> Option<String> {
    let digits = text.trim().strip_prefix('#')?;
    if !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    match digits.len() {
        3 | 4 => Some(format!("#{}", digits.chars().flat_map(|c| [c, c]).collect::<String>().to_lowercase())),
        6 | 8 => Some(format!("#{}", digits.to_lowercase())),
        _ => None,
    }
}

/// Black or white, whichever reads better on the given `#rrggbb[aa]` colour.
fn readable_text_on(hex: &str) -> &'static str {
    let digits = hex.trim_start_matches('#');
    let channel = |start: usize| digits.get(start..start + 2).and_then(|pair| u8::from_str_radix(pair, 16).ok()).unwrap_or(0) as f32 / 255.0;
    let luminance = 0.2126 * channel(0) + 0.7152 * channel(2) + 0.0722 * channel(4);
    if luminance > 0.55 { "#000000" } else { "#ffffff" }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_folder;

    fn write(folder: &Path, name: &str, text: &str) -> PathBuf {
        std::fs::create_dir_all(folder).unwrap();
        let path = folder.join(name);
        std::fs::write(&path, text).unwrap();
        path
    }

    #[test]
    fn dark_theme_with_include_and_token_colours() {
        let folder = test_folder("theme-dark");
        write(&folder, "base.json", r##"{ "colors": { "editor.background": "#111111", "button.background": "#ffcc00", "terminal.ansiRed": "#f00" },
            "tokenColors": [ { "scope": "comment", "settings": { "foreground": "#777777", "fontStyle": "italic" } } ] }"##);
        let path = write(&folder, "dark.json", r##"{
            // a comment
            "include": "./base.json",
            "colors": { "editor.background": "#1e1e1e", "editor.foreground": "#d4d4d4", },
            "tokenColors": [
                { "scope": ["keyword", "storage.modifier"], "settings": { "foreground": "#569cd6" } },
                { "scope": "keyword.control", "settings": { "foreground": "#c586c0", "fontStyle": "bold italic" } },
                { "scope": "string, string.quoted", "settings": { "foreground": "#ce9178" } },
                { "scope": "source.js string", "settings": { "foreground": "#000000" } }
            ]
        }"##);
        let theme = convert_theme(&path, "Demo Dark", "vs-dark").unwrap();
        std::fs::remove_dir_all(&folder).ok();

        assert_eq!(theme["name"], "Demo Dark");
        assert_eq!(theme["mode"], "dark");
        assert_eq!(theme["colors"]["background"], "#1e1e1e");
        assert_eq!(theme["colors"]["base.red"], "#ff0000");
        assert_eq!(theme["colors"]["primary.foreground"], "#000000");
        assert_eq!(theme["highlight"]["editor.foreground"], "#d4d4d4");
        let syntax = &theme["highlight"]["syntax"];
        assert_eq!(syntax["keyword"]["color"], "#c586c0");
        assert_eq!(syntax["keyword"]["font_weight"], 700);
        assert_eq!(syntax["operator"]["color"], "#569cd6");
        assert_eq!(syntax["string"]["color"], "#ce9178");
        assert_eq!(syntax["comment"]["font_style"], "italic");
        assert!(syntax.get("tag").is_none());
    }

    #[test]
    fn light_theme_and_ties_go_to_the_later_rule() {
        let folder = test_folder("theme-light");
        let path = write(&folder, "light.json", r##"{ "colors": { "editor.background": "#ffffff" }, "tokenColors": [
            { "scope": "entity.name.function", "settings": { "foreground": "#111111" } },
            { "scope": "entity.name.function", "settings": { "foreground": "#795e26" } },
            { "settings": { "foreground": "#000000" } }
        ] }"##);
        let theme = convert_theme(&path, "Demo Light", "vs").unwrap();
        std::fs::remove_dir_all(&folder).ok();
        assert_eq!(theme["mode"], "light");
        assert_eq!(theme["highlight"]["syntax"]["function"]["color"], "#795e26");
    }

    #[test]
    fn include_cycles_fail_cleanly() {
        let folder = test_folder("theme-cycle");
        let path = write(&folder, "a.json", r#"{ "include": "./a.json" }"#);
        let result = convert_theme(&path, "Loop", "vs-dark");
        std::fs::remove_dir_all(&folder).ok();
        assert!(result.is_err());
    }

    #[test]
    fn colours_are_normalized() {
        assert_eq!(normalize_color("#AbC").as_deref(), Some("#aabbcc"));
        assert_eq!(normalize_color("#11223344").as_deref(), Some("#11223344"));
        assert_eq!(normalize_color("red"), None);
    }
}
