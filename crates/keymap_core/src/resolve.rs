// Mirai's own code; the removal rules follow rscode's Resolver::handle_removals (keybindings.rs, from VS Code's
// keybindingResolver.ts).
//! Defaults plus the user's keybindings.json: user entries come after the defaults so they win, and "-command"
//! entries take defaults away.

use serde_json::Value;

use crate::aliases::mirai_command_for_vscode;
use crate::context_key::{implies, Expr};
use crate::keys::vscode_to_gpui;
use crate::user_file::UserBinding;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DefaultBinding {
    pub command: String,
    /// GPUI key text ("ctrl-shift-p"); None for a command with no default key.
    pub key: Option<String>,
    pub when: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Default,
    User,
}

#[derive(Clone, Debug)]
pub struct ResolvedBinding {
    /// A Mirai command id; VS Code ids from the user's file are already mapped.
    pub command: String,
    /// GPUI key text.
    pub key: String,
    pub when: Option<Expr>,
    /// The `when` as written, for showing it.
    pub when_text: Option<String>,
    pub source: Source,
    pub args: Option<Value>,
}

/// The bindings in force, defaults first, and a line for each user entry that could not be used.
#[derive(Clone, Debug, Default)]
pub struct Resolved {
    pub bindings: Vec<ResolvedBinding>,
    pub problems: Vec<String>,
}

/// The command a user entry means: a VS Code id becomes Mirai's, anything else stays as written.
pub fn command_id(written: &str) -> String {
    mirai_command_for_vscode(written).map(str::to_string).unwrap_or_else(|| written.to_string())
}

pub fn resolve(defaults: &[DefaultBinding], user: &[UserBinding]) -> Resolved {
    let mut problems = Vec::new();
    let mut bindings: Vec<ResolvedBinding> = defaults
        .iter()
        .filter_map(|default| {
            let key = default.key.clone()?;
            let when = default.when.as_deref().and_then(Expr::deserialize);
            Some(ResolvedBinding { command: default.command.clone(), key, when, when_text: default.when.clone(), source: Source::Default, args: None })
        })
        .collect();

    let mut added = Vec::new();
    for entry in user {
        let command = command_id(&entry.command);
        let key = if entry.key.is_empty() {
            None
        } else {
            match vscode_to_gpui(&entry.key) {
                Some(key) => Some(key),
                None => {
                    problems.push(format!("\"{}\" for {}: this key can't be used in Mirai", entry.key, entry.command));
                    continue;
                }
            }
        };
        let when = match entry.when.as_deref() {
            Some(text) => match Expr::deserialize(text) {
                Some(expr) => Some(expr),
                None => {
                    problems.push(format!("\"{text}\" for {}: the when clause could not be read", entry.command));
                    continue;
                }
            },
            None => None,
        };
        if entry.remove {
            bindings.retain(|binding| !(binding.source == Source::Default && binding.command == command && targeted(binding, key.as_deref(), when.as_ref())));
            continue;
        }
        let Some(key) = key else { continue };
        added.push(ResolvedBinding { command, key, when, when_text: entry.when.clone(), source: Source::User, args: entry.args.clone() });
    }
    bindings.extend(added);
    Resolved { bindings, problems }
}

/// A removal hits a default when its key (if any) is the default's key or a first part of its chords, and its
/// `when` (if any) covers the default's.
fn targeted(default: &ResolvedBinding, key: Option<&str>, when: Option<&Expr>) -> bool {
    if let Some(key) = key {
        let default_chords: Vec<&str> = default.key.split_whitespace().collect();
        let removal_chords: Vec<&str> = key.split_whitespace().collect();
        if removal_chords.iter().enumerate().any(|(index, chord)| default_chords.get(index) != Some(chord)) {
            return false;
        }
    }
    if let Some(when) = when.filter(|when| !when.is_true()) {
        let Some(default_when) = &default.when else { return false };
        if !when_is_entirely_included(default_when.substitute_constants().as_ref(), when.substitute_constants().as_ref()) {
            return false;
        }
    }
    true
}

/// True when `a` implies `b`; a missing or `true` `b` includes everything.
fn when_is_entirely_included(a: Option<&Expr>, b: Option<&Expr>) -> bool {
    if b.is_none_or(Expr::is_true) {
        return true;
    }
    match a {
        None => false,
        Some(a) if a.is_true() => false,
        Some(a) => implies(a, b.expect("checked above")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn default(command: &str, key: Option<&str>, when: Option<&str>) -> DefaultBinding {
        DefaultBinding { command: command.into(), key: key.map(str::to_string), when: when.map(str::to_string) }
    }

    fn user(key: &str, command: &str, when: Option<&str>) -> UserBinding {
        let (remove, command) = match command.strip_prefix('-') {
            Some(rest) => (true, rest.to_string()),
            None => (false, command.to_string()),
        };
        UserBinding { key: key.into(), command, remove, when: when.map(str::to_string), args: None }
    }

    fn keys(resolved: &Resolved) -> Vec<(String, String, Source)> {
        resolved.bindings.iter().map(|binding| (binding.command.clone(), binding.key.clone(), binding.source)).collect()
    }

    #[test]
    fn user_entries_come_after_defaults() {
        let resolved = resolve(&[default("mirai.saveFile", Some("ctrl-s"), None), default("mirai.toggleTheme", None, None)], &[user("ctrl+alt+s", "mirai.saveFile", None)]);
        assert_eq!(keys(&resolved), [("mirai.saveFile".into(), "ctrl-s".into(), Source::Default), ("mirai.saveFile".into(), "ctrl-alt-s".into(), Source::User)]);
    }

    #[test]
    fn removal_with_a_key_takes_only_that_key() {
        let defaults = [default("a", Some("ctrl-a"), None), default("a", Some("ctrl-b"), None), default("b", Some("ctrl-a"), None)];
        let resolved = resolve(&defaults, &[user("ctrl+a", "-a", None)]);
        assert_eq!(keys(&resolved), [("a".into(), "ctrl-b".into(), Source::Default), ("b".into(), "ctrl-a".into(), Source::Default)]);
    }

    #[test]
    fn removal_without_a_key_takes_every_default_of_the_command() {
        let defaults = [default("a", Some("ctrl-a"), None), default("a", Some("ctrl-k ctrl-a"), None)];
        assert!(resolve(&defaults, &[user("", "-a", None)]).bindings.is_empty());
    }

    #[test]
    fn removal_matches_the_first_chords() {
        let defaults = [default("a", Some("ctrl-k ctrl-a"), None)];
        assert!(resolve(&defaults, &[user("ctrl+k", "-a", None)]).bindings.is_empty());
        assert_eq!(resolve(&defaults, &[user("ctrl+j", "-a", None)]).bindings.len(), 1);
    }

    #[test]
    fn removal_when_must_cover_the_defaults_when() {
        let defaults = [default("a", Some("f2"), Some("editorTextFocus && !editorReadonly")), default("a", Some("f2"), None)];
        let resolved = resolve(&defaults, &[user("f2", "-a", Some("editorTextFocus"))]);
        assert_eq!(resolved.bindings.len(), 1);
        assert!(resolved.bindings[0].when.is_none());
    }

    #[test]
    fn removals_do_not_touch_user_entries() {
        let resolved = resolve(&[], &[user("f5", "a", None), user("f5", "-a", None)]);
        assert_eq!(resolved.bindings.len(), 1);
    }

    #[test]
    fn vscode_ids_map_to_mirai_ids() {
        let resolved = resolve(&[], &[user("ctrl+e", "workbench.action.quickOpen", None)]);
        assert_eq!(resolved.bindings[0].command, "mirai.openFileFinder");
    }

    #[test]
    fn bad_keys_and_whens_are_reported() {
        let resolved = resolve(&[], &[user("ctrl+[KeyA]", "a", None), user("f5", "b", Some("a && && b")), user("f6", "c", Some("a =~ b"))]);
        assert!(resolved.bindings.is_empty());
        assert_eq!(resolved.problems.len(), 3, "{:?}", resolved.problems);
    }
}
