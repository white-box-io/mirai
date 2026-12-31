//! Variables that extensions add to every terminal, like VS Code's `environmentVariableCollection`.
//! The Claude Code extension uses it to give each terminal `CLAUDE_CODE_SSE_PORT`, which is how a `claude`
//! started in that terminal finds the editor it runs in. Without it, Claude looks for another editor (VS Code).

use std::collections::HashMap;
use std::sync::Mutex;

/// How a variable changes the terminal's value (VS Code's `EnvironmentVariableMutatorType`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnvChange {
    Replace,
    Append,
    Prepend,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnvRule {
    pub variable: String,
    pub value: String,
    pub change: EnvChange,
}

/// Each extension's rules, by extension id; a new collection replaces the extension's old one.
static RULES: Mutex<Option<HashMap<String, Vec<EnvRule>>>> = Mutex::new(None);

pub fn set_extension_env(extension: &str, rules: Vec<EnvRule>) {
    let Ok(mut slot) = RULES.lock() else { return };
    let map = slot.get_or_insert_with(HashMap::new);
    if rules.is_empty() {
        map.remove(extension);
    } else {
        map.insert(extension.to_string(), rules);
    }
    // Agents are not terminals, but a Claude they run should find Mirai the same way (`paths::ide`).
    let port = map.values().flatten().find(|rule| rule.variable == paths::ide::SSE_PORT && rule.change == EnvChange::Replace).map(|rule| rule.value.clone());
    paths::ide::set_sse_port(port);
}

/// Applies every extension's rules on top of `env` (a variable missing from `env` starts from Mirai's own).
pub(crate) fn apply(env: &mut HashMap<String, String>) {
    let Ok(slot) = RULES.lock() else { return };
    let Some(map) = slot.as_ref() else { return };
    for rule in map.values().flatten() {
        apply_rule(env, rule, |name| std::env::var(name).ok());
    }
}

fn apply_rule(env: &mut HashMap<String, String>, rule: &EnvRule, inherited: impl Fn(&str) -> Option<String>) {
    let current = env.get(&rule.variable).cloned().or_else(|| inherited(&rule.variable)).unwrap_or_default();
    let next = match rule.change {
        EnvChange::Replace => rule.value.clone(),
        EnvChange::Append => format!("{current}{}", rule.value),
        EnvChange::Prepend => format!("{}{current}", rule.value),
    };
    env.insert(rule.variable.clone(), next);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(variable: &str, value: &str, change: EnvChange) -> EnvRule {
        EnvRule { variable: variable.into(), value: value.into(), change }
    }

    #[::core::prelude::v1::test]
    fn replace_append_and_prepend() {
        let mut env = HashMap::from([("PATH".to_string(), "b".to_string())]);
        apply_rule(&mut env, &rule("PORT", "1234", EnvChange::Replace), |_| None);
        apply_rule(&mut env, &rule("PATH", ";c", EnvChange::Append), |_| None);
        apply_rule(&mut env, &rule("PATH", "a;", EnvChange::Prepend), |_| None);
        apply_rule(&mut env, &rule("HOME_X", "/x", EnvChange::Append), |_| Some("/home".into()));
        assert_eq!(env["PORT"], "1234");
        assert_eq!(env["PATH"], "a;b;c");
        assert_eq!(env["HOME_X"], "/home/x");
    }
}
