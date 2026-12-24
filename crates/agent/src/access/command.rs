//! Reads a shell command well enough to say whether every part of it matches an allowed rule.
//! Anything it cannot be sure about is refused, so you are asked.

/// Commands that only read; a read-only session may run them.
const READ_ONLY_COMMANDS: &[&str] = &["git status", "git diff", "git log", "ls", "dir", "rg", "cat", "type"];
/// Options that make one of those commands write a file or run a program.
const WRITING_OPTIONS: &[&str] = &["--output", "--pre", "--ext-diff", "--textconv", "--hostname-bin"];
const MAX_WRAPPERS: usize = 3;

/// The words of each command in a line.
pub(super) type Parts = Vec<Vec<String>>;

#[derive(Clone, Copy, PartialEq)]
enum Shell {
    /// Could be any shell, cmd included, where single quotes quote nothing.
    Unknown,
    /// A wrapper said bash or PowerShell.
    Quoting,
    Cmd,
}

pub fn command_is_allowed(command: &str, rules: &[String]) -> bool {
    parts_of(command).is_some_and(|parts| parts.iter().all(|words| matches_any(words, rules.iter().map(String::as_str))))
}

pub(super) fn reads_only_or_allowed(command: &str, rules: &[String]) -> bool {
    parts_of(command).is_some_and(|parts| {
        parts.iter().all(|words| {
            matches_any(words, rules.iter().map(String::as_str)) || (matches_any(words, READ_ONLY_COMMANDS.iter().copied()) && !has_writing_option(words))
        })
    })
}

/// None when the command cannot be trusted to be read correctly. Never an empty list.
pub(super) fn parts_of(command: &str) -> Option<Parts> {
    parse(command, Shell::Unknown, 0)
}

/// "C:\tools\Git.exe" -> "git".
pub(super) fn program_name(word: &str) -> String {
    let name = word.rsplit(['/', '\\']).next().unwrap_or(word).to_lowercase();
    name.strip_suffix(".exe").map(String::from).unwrap_or(name)
}

fn matches_any<'a>(words: &[String], rules: impl Iterator<Item = &'a str>) -> bool {
    let mut rules = rules;
    rules.any(|rule| {
        let rule_words: Vec<&str> = rule.split_whitespace().collect();
        !rule_words.is_empty() && words.len() >= rule_words.len() && rule_words.iter().zip(words).all(|(rule_word, word)| rule_word == word)
    })
}

/// Long options may be shortened ("--outp"), so a start of a listed one counts too.
fn has_writing_option(words: &[String]) -> bool {
    words.iter().any(|word| {
        let name = word.split('=').next().unwrap_or_default();
        name.len() > 3 && name.starts_with("--") && WRITING_OPTIONS.iter().any(|option| option.starts_with(name))
    })
}

fn parse(command: &str, shell: Shell, depth: usize) -> Option<Parts> {
    if depth > MAX_WRAPPERS {
        return None;
    }
    if let Some([words]) = split_parts(command, Shell::Quoting).as_deref() {
        if let Some((inner_shell, script)) = wrapped_script(words) {
            return parse(&script, inner_shell, depth + 1);
        }
    }
    split_parts(command, shell).filter(|parts| !parts.is_empty())
}

/// The script inside `pwsh -c …`, `cmd /c …` or `bash -lc …`.
fn wrapped_script(words: &[String]) -> Option<(Shell, String)> {
    let program = program_name(words.first()?);
    let mut rest = words[1..].iter();
    while let Some(flag) = rest.next() {
        let flag = flag.to_lowercase();
        let (shell, one_word) = match (program.as_str(), flag.as_str()) {
            ("powershell" | "pwsh", "-noprofile" | "-nologo" | "-noninteractive" | "-nop") => continue,
            ("cmd", "/d" | "/s") => continue,
            ("bash" | "sh", "-l" | "-i" | "--login") => continue,
            ("powershell" | "pwsh", "-command" | "-c") => (Shell::Quoting, false),
            ("cmd", "/c") => (Shell::Cmd, false),
            ("bash" | "sh", "-c" | "-lc" | "-ic" | "-lic") => (Shell::Quoting, true),
            _ => return None,
        };
        let script: Vec<&str> = rest.map(String::as_str).collect();
        // Bash takes one word as the script; the others run everything that follows.
        if script.is_empty() || (one_word && script.len() != 1) {
            return None;
        }
        return Some((shell, script.join(" ")));
    }
    None
}

fn has_forbidden_text(command: &str) -> bool {
    // PowerShell also reads curly quotes as quotes.
    command.contains("$(") || command.contains(['`', '>', '<', '\u{2018}', '\u{2019}', '\u{201a}', '\u{201b}', '\u{201c}', '\u{201d}', '\u{201e}'])
}

/// Splits on `&&`, `||`, `;`, `|` and new lines outside quotes.
fn split_parts(command: &str, shell: Shell) -> Option<Parts> {
    if has_forbidden_text(command) {
        return None;
    }
    let mut parts = Parts::new();
    let mut words: Vec<String> = Vec::new();
    let mut word: Option<String> = None;
    let mut quote: Option<char> = None;
    let mut characters = command.chars().peekable();
    while let Some(character) = characters.next() {
        // Bash keeps the quote open after `\"`, PowerShell does not: refuse rather than guess.
        if character == '\\' && matches!(characters.peek(), Some('"' | '\'')) {
            return None;
        }
        if let Some(open) = quote {
            if character == open {
                quote = None;
            } else if open == '\'' && shell == Shell::Unknown && matches!(character, '&' | '|') {
                return None;
            } else {
                word.get_or_insert_default().push(character);
            }
            continue;
        }
        let ends_part = match character {
            '"' => {
                quote = Some(character);
                word.get_or_insert_default();
                continue;
            }
            '\'' if shell != Shell::Cmd => {
                quote = Some(character);
                word.get_or_insert_default();
                continue;
            }
            '&' => {
                characters.next_if_eq(&'&')?;
                true
            }
            '|' => {
                characters.next_if_eq(&'|');
                true
            }
            ';' | '\n' | '\r' => true,
            // Sub-commands and script blocks run code of their own.
            '(' | ')' | '{' | '}' => return None,
            // A comment could hide a quote from this reader.
            '#' if word.is_none() => return None,
            '^' if shell == Shell::Cmd => return None,
            _ => false,
        };
        if ends_part || character.is_whitespace() {
            words.extend(word.take());
        } else {
            word.get_or_insert_default().push(character);
        }
        if ends_part && !words.is_empty() {
            parts.push(std::mem::take(&mut words));
        }
    }
    if quote.is_some() {
        return None;
    }
    words.extend(word);
    if !words.is_empty() {
        parts.push(words);
    }
    Some(parts)
}
