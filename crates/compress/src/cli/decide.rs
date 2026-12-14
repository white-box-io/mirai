//! Which Bash commands the hook rewrites. Anything unsure passes through untouched.

const INTERACTIVE_PROGRAMS: &[&str] = &["vim", "vi", "nvim", "nano", "emacs", "less", "more", "man", "ssh", "sftp", "telnet", "top", "htop", "watch", "tmux", "screen"];
const REPL_PROGRAMS: &[&str] = &["mysql", "psql", "sqlite3","python", "python3", "node", "irb", "php", "bash", "sh", "zsh", "pwsh", "powershell"];
/// `command <cmd>` is the agent's way to ask for the raw, unshortened output.
const OWN_PROGRAMS: &[&str] = &["mirai-compress", "rtk", "command"];
const SEGMENT_SEPARATORS: &[&str] = &["&&", "||", ";", "|"];

pub fn should_rewrite(command: &str) -> bool {
    let trimmed = command.trim();
    if trimmed.is_empty() || trimmed.contains("<<") {
        return false;
    }
    if starts_with_own_program(trimmed) || writes_to_file(trimmed) || runs_in_background(trimmed) {
        return false;
    }
    let segments = split_segments(trimmed);
    if segments.len() == 1 && first_program(segments[0]) == "cd" {
        return false;
    }
    !segments.iter().any(|segment| is_interactive(segment))
}

fn starts_with_own_program(command: &str) -> bool {
    OWN_PROGRAMS.contains(&first_program(command))
}

fn without_stream_merges(command: &str) -> String {
    ["2>&1", "1>&2", ">&2", "2>/dev/null", ">/dev/null", "&>/dev/null"].iter().fold(command.to_string(), |text, merge| text.replace(merge, " "))
}

fn writes_to_file(command: &str) -> bool {
    without_stream_merges(command).contains('>')
}

fn runs_in_background(command: &str) -> bool {
    without_stream_merges(command).replace("&&", " ").contains('&')
}

fn split_segments(command: &str) -> Vec<&str> {
    let mut segments = vec![command];
    for separator in SEGMENT_SEPARATORS {
        segments = segments.into_iter().flat_map(|segment| segment.split(separator)).collect();
    }
    segments.into_iter().map(str::trim).filter(|segment| !segment.is_empty()).collect()
}

fn words_after_env(segment: &str) -> Vec<&str> {
    let mut words: Vec<&str> = segment.split_whitespace().collect();
    while words.first().is_some_and(|word| word.contains('=') && !word.starts_with('-')) {
        words.remove(0);
    }
    words
}

fn first_program(segment: &str) -> &str {
    let words = words_after_env(segment);
    let program = words.first().copied().unwrap_or_default();
    let name = program.rsplit(['/', '\\']).next().unwrap_or(program);
    name.strip_suffix(".exe").unwrap_or(name)
}

fn is_interactive(segment: &str) -> bool {
    let program = first_program(segment);
    if INTERACTIVE_PROGRAMS.contains(&program) {
        return true;
    }
    (REPL_PROGRAMS.contains(&program) && words_after_env(segment).len() == 1) || is_long_running(segment)
}

/// Apps, dev servers and watchers: output is held until the command ends, so they would look stuck.
const LONG_RUNNING: &[&str] = &["cargo run", "cargo watch", "npm run dev", "npm start", "pnpm dev", "pnpm run dev", "yarn dev", "bun dev", "vite", "next dev", "php artisan serve", "php -S", "python -m http.server", "tail -f"];

fn is_long_running(segment: &str) -> bool {
    let words = words_after_env(segment).join(" ");
    LONG_RUNNING.iter().any(|prefix| words == *prefix || words.starts_with(&format!("{prefix} ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apps_and_dev_servers_pass_through() {
        assert!(!should_rewrite("cargo run -p ui --example gallery"));
        assert!(!should_rewrite("cd web && npm run dev"));
        assert!(should_rewrite("cargo test -p ui"));
    }

    #[test]
    fn normal_commands_are_rewritten() {
        for command in ["cargo test", "git status", "cd src && cargo build 2>&1", "FOO=1 npm test", "ls | head -5", "python script.py", "cargo build 2>&1 | tail"] {
            assert!(should_rewrite(command), "{command}");
        }
    }

    #[test]
    fn own_and_rtk_commands_pass_through() {
        assert!(!should_rewrite("mirai-compress run -- ls"));
        assert!(!should_rewrite("rtk git status"));
        assert!(!should_rewrite("/usr/bin/rtk ls"));
    }

    #[test]
    fn heredocs_and_file_redirects_pass_through() {
        assert!(!should_rewrite("cat <<EOF\nhi\nEOF"));
        assert!(!should_rewrite("echo hi > out.txt"));
        assert!(!should_rewrite("echo hi >> out.txt"));
        assert!(!should_rewrite("cargo build 2> errors.txt"));
    }

    #[test]
    fn interactive_programs_pass_through() {
        for command in ["vim a.txt", "less log.txt", "ssh host", "top", "python", "node", "git log | less", "cd x && vim y"] {
            assert!(!should_rewrite(command), "{command}");
        }
    }

    #[test]
    fn lone_cd_and_background_pass_through() {
        assert!(!should_rewrite("cd src"));
        assert!(!should_rewrite("cd /tmp && "));
        assert!(!should_rewrite("npm run dev &"));
        assert!(!should_rewrite("sleep 5 & echo hi"));
    }

    #[test]
    fn empty_command_passes_through() {
        assert!(!should_rewrite("   "));
    }
}
