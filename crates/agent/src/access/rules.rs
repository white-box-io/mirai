//! What "Always allow …" offers for a command.

use super::command::{parts_of, program_name};

/// Programs that can do anything with their arguments: never offered.
const NEVER_OFFERED: &[&str] = &[
    "rm", "del", "erase", "rmdir", "rd", "remove-item", "ri", "sudo", "ssh", "scp", "curl", "wget", "iwr", "irm", "iex", "bash", "sh", "cmd",
    "powershell", "pwsh", "python", "python3", "py", "node", "php", "perl", "ruby", "npx", "env", "xargs", "wsl", "start", "start-process",
    "invoke-expression", "invoke-command", "invoke-webrequest", "invoke-restmethod",
];
/// Programs whose first word alone says too little.
const WITH_SUBCOMMAND: &[&str] = &["cargo", "git", "npm", "pnpm", "yarn", "go", "dotnet", "docker", "composer"];
const NEVER_OFFERED_SUBCOMMANDS: &[(&str, &[&str])] = &[
    ("git", &["push", "reset", "clean"]),
    ("npm", &["exec", "x"]),
    ("pnpm", &["exec", "dlx"]),
    ("yarn", &["exec", "dlx"]),
    ("docker", &["run", "exec"]),
];

pub fn suggested_rule(command: &str) -> Option<String> {
    let parts = parts_of(command)?;
    let [words] = parts.as_slice() else { return None };
    let first = words.first()?;
    let program = program_name(first);
    if first.contains(char::is_whitespace) || NEVER_OFFERED.contains(&program.as_str()) {
        return None;
    }
    if !WITH_SUBCOMMAND.contains(&program.as_str()) {
        return Some(first.clone());
    }
    let second = plain_word(words.get(1)?)?;
    if NEVER_OFFERED_SUBCOMMANDS.iter().any(|(name, subcommands)| *name == program && subcommands.contains(&second)) {
        return None;
    }
    if matches!(program.as_str(), "npm" | "pnpm" | "yarn") && second == "run" {
        return Some(format!("{first} run {}", plain_word(words.get(2)?)?));
    }
    Some(format!("{first} {second}"))
}

/// Not an option and one word, so the rule reads back as written.
fn plain_word(word: &str) -> Option<&str> {
    Some(word).filter(|word| !word.is_empty() && !word.starts_with('-') && !word.contains(char::is_whitespace))
}
