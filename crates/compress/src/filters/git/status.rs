//! `git status` (long format) to short porcelain-style lines. Ported idea: RTK `git_cmd.rs` status helpers.

const MAX_UNTRACKED_SHOWN: usize = 30;

const STATE_MARKERS: [(&str, &str); 9] = [
    ("rebase in progress", "rebase in progress"),
    ("All conflicts fixed but you are still merging", "merge in progress. no conflicts"),
    ("You have unmerged paths", "merge in progress. unresolved conflicts"),
    ("You are currently cherry-picking", "cherry-pick in progress"),
    ("You are currently reverting", "revert in progress"),
    ("You are currently bisecting", "bisect in progress"),
    ("You are in the middle of an am session", "am session in progress"),
    ("You are in a sparse checkout", "sparse checkout enabled"),
    ("You are currently rebasing", "rebase in progress"),
];

const CHANGE_LABELS: [(&str, &str); 9] = [
    ("new file:", "A"),
    ("modified:", "M"),
    ("deleted:", "D"),
    ("renamed:", "R"),
    ("copied:", "C"),
    ("typechange:", "T"),
    ("both modified:", "UU"),
    ("both added:", "AA"),
    ("deleted by them:", "UD"),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
    Header,
    Staged,
    Unstaged,
    Untracked,
    Unmerged,
}

pub fn filter(output: &str, _command: &crate::detect::CommandInfo) -> Option<String> {
    if !is_long_status(output) {
        return None;
    }
    let mut state = StatusLines::default();
    let mut section = Section::Header;

    for raw_line in output.lines() {
        let line = raw_line.trim();
        if line.is_empty() || is_hint(line) {
            continue;
        }
        if let Some(next_section) = section_for_header(line) {
            section = next_section;
            continue;
        }
        state.add(section, line, raw_line);
    }
    Some(state.render())
}

fn is_long_status(output: &str) -> bool {
    output.lines().take(6).any(|line| {
        line.starts_with("On branch ")
            || line.starts_with("HEAD detached")
            || line.starts_with("Not currently on any branch")
    })
}

fn is_hint(line: &str) -> bool {
    let is_parenthesised_hint = line.starts_with('(') && line.ends_with(')');
    is_parenthesised_hint
        || line.starts_with("no changes added to commit")
        || line.starts_with("nothing added to commit")
}

fn section_for_header(line: &str) -> Option<Section> {
    match line {
        "Changes to be committed:" => Some(Section::Staged),
        "Changes not staged for commit:" => Some(Section::Unstaged),
        "Untracked files:" => Some(Section::Untracked),
        "Unmerged paths:" => Some(Section::Unmerged),
        _ => None,
    }
}

#[derive(Default)]
struct StatusLines {
    branch: Option<String>,
    upstream: Option<String>,
    states: Vec<&'static str>,
    changes: Vec<String>,
    untracked: Vec<String>,
    other: Vec<String>,
    clean: bool,
}

impl StatusLines {
    fn add(&mut self, section: Section, line: &str, raw_line: &str) {
        match section {
            Section::Header => self.add_header_line(line),
            Section::Staged => self.add_change(line, true),
            Section::Unstaged => self.add_change(line, false),
            Section::Unmerged => self.add_change(line, false),
            Section::Untracked => self.untracked.push(raw_line.trim().to_string()),
        }
    }

    fn add_header_line(&mut self, line: &str) {
        if let Some(branch) = line.strip_prefix("On branch ") {
            self.branch = Some(branch.to_string());
        } else if line.starts_with("HEAD detached") || line.starts_with("Not currently on any branch") {
            self.branch = Some(line.trim_end_matches('.').to_string());
        } else if line.starts_with("Your branch") || line.starts_with("and have ") {
            self.add_upstream_line(line);
        } else if line.starts_with("nothing to commit") {
            self.clean = true;
        } else if let Some(state) = state_summary(line) {
            if !self.states.contains(&state) {
                self.states.push(state);
            }
        } else if !is_rebase_detail(line) {
            self.other.push(line.to_string());
        }
    }

    fn add_upstream_line(&mut self, line: &str) {
        let text = line.trim_end_matches('.');
        match &mut self.upstream {
            Some(existing) => {
                existing.push(' ');
                existing.push_str(text);
            }
            None => self.upstream = Some(text.to_string()),
        }
    }

    fn add_change(&mut self, line: &str, staged: bool) {
        let Some((label, rest)) = split_change_label(line) else {
            self.other.push(line.to_string());
            return;
        };
        let columns = match (staged, label) {
            (_, "UU" | "AA" | "UD") => label.to_string(),
            (true, _) => format!("{label} "),
            (false, _) => format!(" {label}"),
        };
        self.changes.push(format!("{columns} {}", rest.trim()));
    }

    fn render(self) -> String {
        let mut lines = Vec::new();
        lines.push(match self.branch {
            Some(branch) => format!("* {branch}"),
            None => "* (unknown branch)".to_string(),
        });
        if let Some(upstream) = self.upstream {
            lines.push(upstream);
        }
        lines.extend(self.states.iter().map(|state| state.to_string()));
        lines.extend(self.changes);
        push_untracked(&mut lines, &self.untracked);
        lines.extend(self.other);
        if self.clean {
            lines.push("clean - nothing to commit".to_string());
        }
        lines.join("\n")
    }
}

fn push_untracked(lines: &mut Vec<String>, untracked: &[String]) {
    for path in untracked.iter().take(MAX_UNTRACKED_SHOWN) {
        lines.push(format!("?? {path}"));
    }
    if untracked.len() > MAX_UNTRACKED_SHOWN {
        lines.push(format!("?? ... +{} more untracked", untracked.len() - MAX_UNTRACKED_SHOWN));
    }
}

fn state_summary(line: &str) -> Option<&'static str> {
    STATE_MARKERS
        .iter()
        .find(|(marker, _)| line.contains(marker))
        .map(|(_, summary)| *summary)
}

fn is_rebase_detail(line: &str) -> bool {
    ["Last command done", "Next command to do", "No commands remaining", "You are currently editing", "You are currently splitting"]
        .iter()
        .any(|detail| line.starts_with(detail))
}

fn split_change_label(line: &str) -> Option<(&'static str, &str)> {
    CHANGE_LABELS
        .iter()
        .find_map(|(prefix, label)| line.strip_prefix(prefix).map(|rest| (*label, rest)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detect::CommandInfo;

    fn run(output: &str) -> Option<String> {
        filter(output, &CommandInfo::default())
    }

    #[::core::prelude::v1::test]
    fn clean_tree() {
        let output = "On branch main\nYour branch is up to date with 'origin/main'.\n\nnothing to commit, working tree clean\n";
        assert_eq!(
            run(output).unwrap(),
            "* main\nYour branch is up to date with 'origin/main'\nclean - nothing to commit"
        );
    }

    #[::core::prelude::v1::test]
    fn staged_unstaged_and_untracked() {
        let output = "On branch dev\nChanges to be committed:\n  (use \"git restore --staged <file>...\" to unstage)\n\tnew file:   a.rs\n\nChanges not staged for commit:\n  (use \"git add <file>...\" to update what will be committed)\n\tmodified:   b.rs\n\tdeleted:    c.rs\n\nUntracked files:\n  (use \"git add <file>...\" to include in what will be committed)\n\td.rs\n\n";
        assert_eq!(run(output).unwrap(), "* dev\nA  a.rs\n M b.rs\n D c.rs\n?? d.rs");
    }

    #[::core::prelude::v1::test]
    fn merge_conflicts_keep_state() {
        let output = "On branch main\nYou have unmerged paths.\n  (fix conflicts and run \"git commit\")\n\nUnmerged paths:\n  (use \"git add <file>...\" to mark resolution)\n\tboth modified:   x.rs\n\n";
        let text = run(output).unwrap();
        assert!(text.contains("merge in progress. unresolved conflicts"));
        assert!(text.contains("UU x.rs"));
    }

    #[::core::prelude::v1::test]
    fn caps_long_untracked_lists() {
        let mut output = String::from("On branch main\nUntracked files:\n");
        for number in 0..50 {
            output.push_str(&format!("\tfile{number}.txt\n"));
        }
        let text = run(&output).unwrap();
        assert!(text.contains("?? ... +20 more untracked"));
    }

    #[::core::prelude::v1::test]
    fn short_format_is_left_alone() {
        assert!(run(" M src/a.rs\n?? b.rs\n").is_none());
    }
}
