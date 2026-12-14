//! `cargo build`, `check` and `clippy`: drop progress lines, keep every error block in full and
//! every warning (the first few in full, the rest as one line each). Ported from RTK `cargo_cmd.rs`.

use crate::detect::CommandInfo;
use crate::text::truncate_chars;
use regex::Regex;
use std::sync::LazyLock;

const FULL_WARNING_BLOCKS: usize = 15;
const MAX_BLOCK_LINES: usize = 30;
const PROGRESS_WORDS: [&str; 15] = [
    "Compiling", "Checking", "Downloading", "Downloaded", "Updating", "Locking", "Adding", "Fresh",
    "Blocking", "Building", "Packaging", "Installing", "Documenting", "Fetching", "Unpacking",
];

static BLOCK_START: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(error|warning)(\[[A-Za-z0-9_]+\])?:").expect("valid block regex"));
static LOCATION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*--> (.+)$").expect("valid location regex"));

pub fn filter(output: &str, command: &CommandInfo) -> Option<String> {
    let label = match command.subcommand() {
        Some("check" | "c") => "check",
        Some("clippy") => "clippy",
        _ => "build",
    };
    let parsed = parse(output);
    if parsed.errors.is_empty() && parsed.warnings.is_empty() && parsed.finished.is_none() && parsed.compiled == 0 {
        return None;
    }
    Some(render(&parsed, label))
}

#[derive(Default)]
pub struct Parsed {
    pub compiled: usize,
    pub finished: Option<String>,
    pub errors: Vec<Vec<String>>,
    pub warnings: Vec<Vec<String>>,
    pub other: Vec<String>,
}

pub fn parse(output: &str) -> Parsed {
    let mut parsed = Parsed::default();
    let mut block: Vec<String> = Vec::new();

    for line in output.lines() {
        if block_continues(&block, line) {
            block.push(line.to_string());
            continue;
        }
        close_block(&mut parsed, &mut block);
        classify_line(&mut parsed, &mut block, line);
    }
    close_block(&mut parsed, &mut block);
    parsed
}

fn block_continues(block: &[String], line: &str) -> bool {
    !block.is_empty() && !line.trim().is_empty() && !BLOCK_START.is_match(line) && !is_progress(line)
}

fn classify_line(parsed: &mut Parsed, block: &mut Vec<String>, line: &str) {
    if is_progress(line) {
        if line.trim_start().starts_with("Compiling") {
            parsed.compiled += 1;
        }
    } else if line.trim_start().starts_with("Finished") {
        parsed.finished = Some(line.trim().to_string());
    } else if BLOCK_START.is_match(line) {
        block.push(line.to_string());
    } else if !line.trim().is_empty() {
        parsed.other.push(line.to_string());
    }
}

fn is_progress(line: &str) -> bool {
    let first_word = line.split_whitespace().next().unwrap_or("");
    PROGRESS_WORDS.contains(&first_word)
}

fn close_block(parsed: &mut Parsed, block: &mut Vec<String>) {
    if block.is_empty() {
        return;
    }
    let finished_block = std::mem::take(block);
    let headline = finished_block[0].as_str();
    if is_summary_line(headline) {
        return;
    }
    if headline.starts_with("error") {
        parsed.errors.push(finished_block);
    } else {
        parsed.warnings.push(finished_block);
    }
}

fn is_summary_line(headline: &str) -> bool {
    let lowered = headline.to_ascii_lowercase();
    (lowered.contains("generated") && lowered.contains("warning"))
        || lowered.contains("aborting due to")
        || lowered.contains("could not compile")
}

fn render(parsed: &Parsed, label: &str) -> String {
    let mut lines = vec![summary_line(parsed, label)];
    for block in &parsed.errors {
        lines.extend(capped_block(block));
        lines.push(String::new());
    }
    for (index, block) in parsed.warnings.iter().enumerate() {
        if index < FULL_WARNING_BLOCKS {
            lines.extend(capped_block(block));
            lines.push(String::new());
        } else {
            lines.push(one_line_summary(block));
        }
    }
    lines.extend(parsed.other.iter().map(|line| truncate_chars(line, 200)));
    if let Some(finished) = &parsed.finished {
        lines.push(finished.clone());
    }
    lines.join("\n").trim().to_string()
}

fn summary_line(parsed: &Parsed, label: &str) -> String {
    let (errors, warnings) = (parsed.errors.len(), parsed.warnings.len());
    if errors == 0 && warnings == 0 {
        return format!("cargo {label} ok ({} crates compiled)", parsed.compiled);
    }
    format!("cargo {label}: {errors} errors, {warnings} warnings ({} crates compiled)", parsed.compiled)
}

fn capped_block(block: &[String]) -> Vec<String> {
    let mut lines: Vec<String> = block.iter().take(MAX_BLOCK_LINES).cloned().collect();
    if block.len() > MAX_BLOCK_LINES {
        lines.push(format!("  ... ({} more lines)", block.len() - MAX_BLOCK_LINES));
    }
    lines
}

fn one_line_summary(block: &[String]) -> String {
    let headline = block[0].as_str();
    let location = block.iter().find_map(|line| LOCATION.captures(line)).map(|captures| captures[1].to_string());
    match location {
        Some(place) => format!("{headline} ({place})"),
        None => headline.to_string(),
    }
}

/// Warning headlines with their location, one line each. Used by the test filter.
pub fn warning_lines(output: &str) -> Vec<String> {
    parse(output).warnings.iter().map(|block| one_line_summary(block)).collect()
}

/// Error blocks in full. Used by the test filter when the code did not compile.
pub fn error_blocks(output: &str) -> Vec<String> {
    parse(output).errors.iter().map(|block| capped_block(block).join("\n")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detect::parse_command;

    const CLEAN: &str = "   Compiling libc v0.2.1\n   Compiling serde v1.0.1\n    Finished `dev` profile [unoptimized + debuginfo] target(s) in 4.2s\n";

    const WITH_PROBLEMS: &str = "   Compiling app v0.1.0\nwarning: unused variable: `x`\n --> src/main.rs:2:9\n  |\n2 |     let x = 1;\n  |         ^ help: prefix with underscore: `_x`\n  |\n  = note: `#[warn(unused_variables)]` on by default\n\nerror[E0425]: cannot find value `y` in this scope\n --> src/main.rs:3:5\n  |\n3 |     y;\n  |     ^ not found\n\nwarning: `app` (bin \"app\") generated 1 warning\nerror: could not compile `app` (bin \"app\") due to 1 previous error; 1 warning emitted\n";

    #[::core::prelude::v1::test]
    fn clean_build_is_one_summary() {
        let text = filter(CLEAN, &parse_command("cargo build")).unwrap();
        assert_eq!(
            text,
            "cargo build ok (2 crates compiled)\nFinished `dev` profile [unoptimized + debuginfo] target(s) in 4.2s"
        );
    }

    #[::core::prelude::v1::test]
    fn errors_and_warnings_are_kept() {
        let text = filter(WITH_PROBLEMS, &parse_command("cargo check")).unwrap();
        assert!(text.starts_with("cargo check: 1 errors, 1 warnings (1 crates compiled)"));
        assert!(text.contains("error[E0425]: cannot find value `y` in this scope\n --> src/main.rs:3:5"));
        assert!(text.contains("warning: unused variable: `x`\n --> src/main.rs:2:9"));
        assert!(!text.contains("Compiling"));
        assert!(!text.contains("could not compile"));
    }

    #[::core::prelude::v1::test]
    fn many_warnings_become_one_liners() {
        let mut output = String::new();
        for number in 0..20 {
            output.push_str(&format!("warning: unused import: `m{number}`\n --> src/lib.rs:{number}:5\n  |\n\n"));
        }
        let text = filter(&output, &parse_command("cargo clippy")).unwrap();
        assert!(text.contains("cargo clippy: 0 errors, 20 warnings"));
        assert!(text.contains("warning: unused import: `m19` (src/lib.rs:19:5)"));
    }

    #[::core::prelude::v1::test]
    fn unrelated_text_is_not_claimed() {
        assert!(filter("hello\nworld\n", &parse_command("cargo build")).is_none());
    }
}
