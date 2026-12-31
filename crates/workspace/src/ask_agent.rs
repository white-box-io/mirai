//! Fix and Ask from where an error shows: a Problems row, a failed test, a failed terminal command or text
//! selected in a terminal. Each one only fills the chat box (the file as an `@"path"` chip, the error as text);
//! nothing reaches an agent until the user presses Send, because a run spends their usage.

use std::path::Path;

use editor_pane::{FileProblems, Problem, ProblemSeverity};
use gpui_kit::*;
use test_runner::{TestKind, TestNode, TestState};

use crate::MiraiWindow;

/// Problems or failed tests listed in one "Fix all" at most; the rest are named by count.
const MAX_LISTED: usize = 40;
/// Lines of a failed test's output carried along.
const TEST_OUTPUT_LINES: usize = 40;

/// A fenced block that survives backticks inside the text.
fn fenced(text: &str) -> String {
    let fence = if text.contains("```") { "````" } else { "```" };
    format!("{fence}\n{}\n{fence}", text.trim_end())
}

fn severity_word(severity: ProblemSeverity) -> &'static str {
    match severity {
        ProblemSeverity::Error => "error",
        ProblemSeverity::Warning => "warning",
        ProblemSeverity::Info => "note",
    }
}

fn shown_path(path: &Path, root: &str) -> String {
    path.strip_prefix(root).unwrap_or(path).to_string_lossy().replace('\\', "/")
}

fn last_lines(text: &str, count: usize) -> String {
    let lines: Vec<&str> = text.trim_end().lines().collect();
    lines[lines.len().saturating_sub(count)..].join("\n")
}

pub(crate) fn fix_problem_text(path: &Path, problem: &Problem) -> String {
    format!("Fix this {} in @\"{}\" at line {}:\n\n{}\n", severity_word(problem.severity), path.display(), problem.line + 1, problem.message.trim())
}

/// The problem as context, with the cursor left after it for the user's question.
pub(crate) fn ask_problem_text(path: &Path, problem: &Problem) -> String {
    format!("@\"{}\" line {}, {}: {}\n\n", path.display(), problem.line + 1, severity_word(problem.severity), problem.message.trim())
}

pub(crate) fn fix_all_problems_text(files: &[FileProblems], root: &str) -> Option<String> {
    let rows: Vec<String> = files
        .iter()
        .flat_map(|file| file.problems.iter().map(move |problem| (file, problem)))
        .map(|(file, problem)| format!("- {}:{}:{} {}: {}", shown_path(&file.path, root), problem.line + 1, problem.column + 1, severity_word(problem.severity), problem.message.trim()))
        .collect();
    if rows.is_empty() {
        return None;
    }
    let mut text = format!("Fix these {} problems:\n\n{}", rows.len(), rows.iter().take(MAX_LISTED).cloned().collect::<Vec<_>>().join("\n"));
    if rows.len() > MAX_LISTED {
        text.push_str(&format!("\n- and {} more", rows.len() - MAX_LISTED));
    }
    text.push('\n');
    Some(text)
}

fn test_place(node: &TestNode) -> String {
    let location = node.failure.as_ref().and_then(|failure| failure.location.as_ref());
    match (location, node.file.is_empty(), node.line) {
        (Some(location), _, _) => format!(" ({}:{})", location.file, location.line),
        (None, false, Some(line)) => format!(" ({}:{line})", node.file),
        (None, false, None) => format!(" ({})", node.file),
        _ => String::new(),
    }
}

fn test_details(node: &TestNode) -> String {
    let message = node.failure.as_ref().map(|failure| failure.message.trim().to_string()).unwrap_or_default();
    let output = last_lines(&node.output, TEST_OUTPUT_LINES);
    let body = match (message.is_empty(), output.trim().is_empty()) {
        (false, false) if !output.contains(&message) => format!("{message}\n\n{output}"),
        (false, _) => message,
        (true, false) => output,
        (true, true) => return String::new(),
    };
    format!("\n\n{}", fenced(&body))
}

pub(crate) fn fix_test_text(node: &TestNode) -> String {
    format!("Fix this failing test: {}{}{}\n", node.label, test_place(node), test_details(node))
}

/// Every failed test in the tree, in order.
pub(crate) fn failed_tests(nodes: &[TestNode]) -> Vec<&TestNode> {
    let mut failed = Vec::new();
    fn walk<'a>(nodes: &'a [TestNode], failed: &mut Vec<&'a TestNode>) {
        for node in nodes {
            if node.kind == TestKind::Test && node.state == TestState::Failed {
                failed.push(node);
            }
            walk(&node.children, failed);
        }
    }
    walk(nodes, &mut failed);
    failed
}

pub(crate) fn fix_all_tests_text(nodes: &[TestNode]) -> Option<String> {
    let failed = failed_tests(nodes);
    match failed.len() {
        0 => None,
        1 => Some(fix_test_text(failed[0])),
        count => {
            let parts: Vec<String> = failed.iter().take(MAX_LISTED).map(|node| format!("- {}{}{}", node.label, test_place(node), test_details(node))).collect();
            let more = if count > MAX_LISTED { format!("\n- and {} more", count - MAX_LISTED) } else { String::new() };
            Some(format!("Fix these {count} failing tests:\n\n{}{more}\n", parts.join("\n\n")))
        }
    }
}

pub(crate) fn terminal_text(ask: &terminal::AskAgent) -> String {
    match ask {
        terminal::AskAgent::Selection { shell, text } => format!("From the {shell} terminal:\n\n{}\n\n", fenced(text)),
        terminal::AskAgent::FailedCommand { command, exit, output, cwd } => {
            let command = if command.is_empty() { "The last command".to_string() } else { format!("`{command}`") };
            let place = cwd.as_ref().map(|folder| format!(" in {}", folder.display())).unwrap_or_default();
            let printed = if output.trim().is_empty() { String::new() } else { format!("\n\n{}", fenced(output)) };
            format!("{command} failed with exit code {exit}{place}. Fix this error.{printed}\n")
        }
    }
}

impl MiraiWindow {
    pub(crate) fn fix_problem(&mut self, path: &Path, problem: &Problem, window: &mut Window, cx: &mut Context<Self>) {
        self.put_in_composer(fix_problem_text(path, problem), window, cx);
    }

    pub(crate) fn ask_about_problem(&mut self, path: &Path, problem: &Problem, window: &mut Window, cx: &mut Context<Self>) {
        self.put_in_composer(ask_problem_text(path, problem), window, cx);
    }

    pub(crate) fn fix_all_problems(&mut self, files: &[FileProblems], window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = fix_all_problems_text(files, &self.project_root) {
            self.put_in_composer(text, window, cx);
        }
    }

    pub(crate) fn fix_failed_test(&mut self, node: &TestNode, window: &mut Window, cx: &mut Context<Self>) {
        self.put_in_composer(fix_test_text(node), window, cx);
    }

    pub(crate) fn fix_all_failed_tests(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = fix_all_tests_text(&self.testing.nodes) {
            self.put_in_composer(text, window, cx);
        }
    }

    /// A terminal's Ask or Fix. Terminal panels report without a window, so the text waits for the next frame.
    pub(crate) fn queue_terminal_ask(&mut self, ask: &terminal::AskAgent, cx: &mut Context<Self>) {
        let text = terminal_text(ask);
        self.pending_ask = Some(match self.pending_ask.take() {
            Some(earlier) => format!("{earlier}\n{text}"),
            None => text,
        });
        cx.notify();
    }

    /// Called while drawing: moves a waiting Ask or Fix into the chat box.
    pub(crate) fn flush_pending_ask(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(text) = self.pending_ask.take() else { return };
        cx.defer_in(window, move |this, window, cx| this.put_in_composer(text, window, cx));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn problem(line: u32, message: &str) -> Problem {
        Problem { line, column: 8, severity: ProblemSeverity::Error, message: message.to_string() }
    }

    #[::core::prelude::v1::test]
    fn problem_texts_name_the_file_and_line() {
        let path = PathBuf::from("C:/p/api/login.php");
        assert_eq!(fix_problem_text(&path, &problem(41, "Undefined variable $user")), "Fix this error in @\"C:/p/api/login.php\" at line 42:\n\nUndefined variable $user\n");
        assert!(ask_problem_text(&path, &problem(41, "x")).starts_with("@\"C:/p/api/login.php\" line 42, error: x"));
        let files = vec![FileProblems { path, problems: vec![problem(41, "a"), problem(56, "b")] }];
        assert_eq!(fix_all_problems_text(&files, "C:/p").unwrap(), "Fix these 2 problems:\n\n- api/login.php:42:9 error: a\n- api/login.php:57:9 error: b\n");
        assert_eq!(fix_all_problems_text(&[], "C:/p"), None);
    }

    #[::core::prelude::v1::test]
    fn fences_grow_around_backticks() {
        assert_eq!(fenced("a"), "```\na\n```");
        assert_eq!(fenced("x ``` y"), "````\nx ``` y\n````");
    }

    #[::core::prelude::v1::test]
    fn a_failed_command_reads_as_one_request() {
        let ask = terminal::AskAgent::FailedCommand { command: "php -l a.php".into(), exit: 255, output: "Parse error".into(), cwd: None };
        assert_eq!(terminal_text(&ask), "`php -l a.php` failed with exit code 255. Fix this error.\n\n```\nParse error\n```\n");
    }
}
