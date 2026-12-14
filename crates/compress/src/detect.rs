//! Turns a shell command line into the one command whose output we are compressing.

const SETUP_COMMANDS: [&str; 7] = ["cd", "pushd", "popd", "export", "set", "unset", "source"];
const WRAPPER_COMMANDS: [&str; 6] = ["env", "sudo", "time", "nice", "command", "rtk"];
const PACKAGE_RUNNERS: [&str; 3] = ["npx", "bunx", "pnpx"];
const PACKAGE_MANAGERS: [&str; 4] = ["npm", "pnpm", "yarn", "bun"];
const PYTHON_RUNNERS: [&str; 6] = ["uv", "poetry", "pipenv", "pdm", "rye", "bundle"];

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CommandInfo {
    pub program: String,
    pub args: Vec<String>,
}

impl CommandInfo {
    pub fn is_empty(&self) -> bool {
        self.program.is_empty()
    }

    pub fn normalized(&self) -> String {
        let mut line = self.program.clone();
        for arg in &self.args {
            line.push(' ');
            line.push_str(arg);
        }
        line
    }

    /// The first argument that is not a flag. Git's `-C <path>` and `-c <k=v>` are skipped.
    pub fn subcommand(&self) -> Option<&str> {
        self.positional(0)
    }

    pub fn positional(&self, index: usize) -> Option<&str> {
        let mut arguments = self.args.iter();
        let mut seen = 0;
        while let Some(argument) = arguments.next() {
            if self.program == "git" && (argument == "-C" || argument == "-c") {
                arguments.next();
                continue;
            }
            if argument.starts_with('-') || argument.starts_with('+') {
                continue;
            }
            if seen == index {
                return Some(argument);
            }
            seen += 1;
        }
        None
    }

    /// True for `--long` or a letter inside a short cluster such as `-la`.
    pub fn has_flag(&self, short: char, long: &str) -> bool {
        let long_flag = format!("--{long}");
        self.args
            .iter()
            .take_while(|argument| argument.as_str() != "--")
            .any(|argument| {
                if argument == &long_flag {
                    return true;
                }
                argument.starts_with('-') && !argument.starts_with("--") && argument[1..].contains(short)
            })
    }
}

pub fn parse_command(command: &str) -> CommandInfo {
    let segments = split_segments(command);
    let Some(index) = main_segment_index(&segments) else {
        return CommandInfo::default();
    };
    if touches_pipe(&segments, index) {
        return CommandInfo::default();
    }
    build_info(tokenize(&segments[index].text))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Joiner {
    Start,
    Sequence,
    Pipe,
}

struct Segment {
    text: String,
    joiner_before: Joiner,
}

fn split_segments(command: &str) -> Vec<Segment> {
    let characters: Vec<char> = command.chars().collect();
    let mut segments = Vec::new();
    let mut current = String::new();
    let mut joiner = Joiner::Start;
    let mut quote: Option<char> = None;
    let mut index = 0;

    while index < characters.len() {
        let character = characters[index];
        let previous = index.checked_sub(1).map(|at| characters[at]);
        let next = characters.get(index + 1).copied();

        if let Some(open) = quote {
            current.push(character);
            if character == open {
                quote = None;
            }
        } else if character == '\'' || character == '"' {
            quote = Some(character);
            current.push(character);
        } else if let Some(split) = separator_at(character, previous, next) {
            segments.push(Segment { text: std::mem::take(&mut current), joiner_before: joiner });
            joiner = split.joiner;
            index += split.width;
            continue;
        } else {
            current.push(character);
        }
        index += 1;
    }
    segments.push(Segment { text: current, joiner_before: joiner });
    segments
}

struct Separator {
    joiner: Joiner,
    width: usize,
}

fn separator_at(character: char, previous: Option<char>, next: Option<char>) -> Option<Separator> {
    let sequence = |width| Some(Separator { joiner: Joiner::Sequence, width });
    match character {
        ';' | '\n' => sequence(1),
        '&' if previous == Some('>') || next == Some('>') => None,
        '&' if next == Some('&') => sequence(2),
        '&' => sequence(1),
        '|' if next == Some('|') => sequence(2),
        '|' => Some(Separator { joiner: Joiner::Pipe, width: 1 }),
        _ => None,
    }
}

fn main_segment_index(segments: &[Segment]) -> Option<usize> {
    segments.iter().rposition(|segment| {
        let tokens = tokenize(&segment.text);
        match tokens.first() {
            Some(first) => !SETUP_COMMANDS.contains(&first.as_str()),
            None => false,
        }
    })
}

fn touches_pipe(segments: &[Segment], index: usize) -> bool {
    let pipe_before = segments[index].joiner_before == Joiner::Pipe;
    let pipe_after = segments
        .get(index + 1)
        .is_some_and(|next| next.joiner_before == Joiner::Pipe);
    pipe_before || pipe_after
}

fn tokenize(text: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut started = false;

    for character in text.chars() {
        match quote {
            Some(open) if character == open => quote = None,
            Some(_) => current.push(character),
            None if character == '\'' || character == '"' => {
                quote = Some(character);
                started = true;
            }
            None if character.is_whitespace() => {
                if started || !current.is_empty() {
                    tokens.push(std::mem::take(&mut current));
                    started = false;
                }
            }
            None => current.push(character),
        }
    }
    if started || !current.is_empty() {
        tokens.push(current);
    }
    tokens
}

fn build_info(tokens: Vec<String>) -> CommandInfo {
    let mut tokens = drop_redirects(tokens);
    drop_leading_wrappers(&mut tokens);
    for _ in 0..3 {
        if !unwrap_launcher(&mut tokens) {
            break;
        }
    }
    let mut remaining = tokens.into_iter();
    let Some(first) = remaining.next() else {
        return CommandInfo::default();
    };
    CommandInfo { program: program_name(&first), args: remaining.collect() }
}

fn drop_redirects(tokens: Vec<String>) -> Vec<String> {
    let mut kept = Vec::with_capacity(tokens.len());
    let mut skip_target = false;
    for token in tokens {
        if skip_target {
            skip_target = false;
            continue;
        }
        if is_redirect(&token) {
            skip_target = is_operator_only(&token);
            continue;
        }
        kept.push(token);
    }
    kept
}

fn is_redirect(token: &str) -> bool {
    let starts_with_operator = token.starts_with('>') || token.starts_with('<');
    let numbered = token.chars().next().is_some_and(|c| c.is_ascii_digit())
        && token.trim_start_matches(|c: char| c.is_ascii_digit()).starts_with('>');
    starts_with_operator || numbered
}

fn is_operator_only(token: &str) -> bool {
    !token.contains('&') && token.chars().all(|c| c.is_ascii_digit() || c == '>' || c == '<')
}

fn drop_leading_wrappers(tokens: &mut Vec<String>) {
    while let Some(first) = tokens.first() {
        let is_assignment = is_env_assignment(first);
        let is_wrapper = WRAPPER_COMMANDS.contains(&program_name(first).as_str());
        if !is_assignment && !is_wrapper {
            break;
        }
        tokens.remove(0);
    }
}

fn is_env_assignment(token: &str) -> bool {
    let Some((name, _)) = token.split_once('=') else {
        return false;
    };
    let mut characters = name.chars();
    let starts_well = characters.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_');
    starts_well && characters.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Removes one launcher layer (`npx x`, `pnpm exec x`, `python -m x`, `uv run x`). True if it did.
fn unwrap_launcher(tokens: &mut Vec<String>) -> bool {
    let Some(first) = tokens.first() else {
        return false;
    };
    let program = program_name(first);
    let second = tokens.get(1).map(String::as_str);

    if PACKAGE_RUNNERS.contains(&program.as_str()) {
        return drop_launcher_tokens(tokens, 1);
    }
    if PACKAGE_MANAGERS.contains(&program.as_str()) && matches!(second, Some("exec" | "dlx" | "x")) {
        return drop_launcher_tokens(tokens, 2);
    }
    if PYTHON_RUNNERS.contains(&program.as_str()) && matches!(second, Some("run" | "exec")) {
        return drop_launcher_tokens(tokens, 2);
    }
    if matches!(program.as_str(), "python" | "python3" | "py") && second == Some("-m") && tokens.len() > 2 {
        tokens.drain(0..2);
        return true;
    }
    if program == "php" && tokens.len() > 1 && !tokens[1].starts_with('-') {
        tokens.remove(0);
        return true;
    }
    false
}

fn drop_launcher_tokens(tokens: &mut Vec<String>, count: usize) -> bool {
    tokens.drain(0..count.min(tokens.len()));
    while tokens.first().is_some_and(|token| token.starts_with('-')) {
        tokens.remove(0);
    }
    true
}

fn program_name(token: &str) -> String {
    let file_name = token.rsplit(['/', '\\']).next().unwrap_or(token).to_ascii_lowercase();
    let without_extension = [".exe", ".cmd", ".bat", ".ps1", ".phar"]
        .iter()
        .find_map(|extension| file_name.strip_suffix(extension))
        .unwrap_or(&file_name);
    match without_extension {
        "py.test" => "pytest".to_string(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn program_and_sub(command: &str) -> (String, Option<String>) {
        let info = parse_command(command);
        (info.program.clone(), info.subcommand().map(str::to_string))
    }

    #[::core::prelude::v1::test]
    fn plain_command() {
        assert_eq!(program_and_sub("git status"), ("git".into(), Some("status".into())));
    }

    #[::core::prelude::v1::test]
    fn strips_cd_env_and_redirects() {
        let info = parse_command("cd app && RUST_LOG=debug cargo test -p core 2>&1");
        assert_eq!(info.program, "cargo");
        assert_eq!(info.args, vec!["test", "-p", "core"]);
    }

    #[::core::prelude::v1::test]
    fn pipes_have_no_program() {
        assert!(parse_command("cargo test | tail -20").is_empty());
        assert!(parse_command("grep foo file | wc -l").is_empty());
    }

    #[::core::prelude::v1::test]
    fn quoted_pipe_is_not_a_pipe() {
        let info = parse_command("rg \"a|b\" src");
        assert_eq!(info.program, "rg");
        assert_eq!(info.args, vec!["a|b", "src"]);
    }

    #[::core::prelude::v1::test]
    fn git_global_options_are_skipped() {
        assert_eq!(program_and_sub("git -C repo --no-pager log -5").1, Some("log".into()));
    }

    #[::core::prelude::v1::test]
    fn launchers_are_unwrapped() {
        assert_eq!(parse_command("npx -y tsc --noEmit").program, "tsc");
        assert_eq!(parse_command("python -m pytest -q").program, "pytest");
        assert_eq!(parse_command("uv run ruff check .").program, "ruff");
        assert_eq!(parse_command("php vendor/bin/phpunit --colors").program, "phpunit");
        assert_eq!(parse_command("C:\\bin\\cargo.exe build").program, "cargo");
    }

    #[::core::prelude::v1::test]
    fn flag_clusters() {
        let info = parse_command("ls -la src");
        assert!(info.has_flag('a', "all"));
        assert!(info.has_flag('l', "long"));
        assert!(!info.has_flag('R', "recursive"));
    }

    #[::core::prelude::v1::test]
    fn empty_command() {
        assert!(parse_command("").is_empty());
        assert!(parse_command("cd foo").is_empty());
    }
}
