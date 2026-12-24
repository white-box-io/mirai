//! Parses check-command output into project problems.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProblemLevel { Error, Warning, Info }

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectProblem {
    pub path: String,
    pub line: u32,
    pub column: u32,
    pub severity: ProblemLevel,
    pub message: String,
    pub check: String,
}

pub fn parse_check_output(check_name: &str, command: &str, output: &str, project_root: &Path) -> Vec<ProjectProblem> {
    if command == "builtin:json" { return parse_json(check_name, output, project_root); }
    if command.contains("php -l") { return parse_php(check_name, output, project_root); }
    if command.contains("node --check") { return parse_node(check_name, output, project_root); }
    if command.contains("eslint") { return parse_eslint(check_name, output, project_root); }
    if command.contains("tsc") { return parse_tsc(check_name, output, project_root); }
    if command.contains("cargo") || command.contains("rustc") { return parse_rust(check_name, output, project_root); }
    Vec::new()
}

fn problem(root: &Path, path: &str, line: u32, column: u32, severity: ProblemLevel, message: &str, check: &str) -> ProjectProblem {
    let path = PathBuf::from(path.trim().replace('/', "\\"));
    let absolute = if path.is_absolute() { path.clone() } else { root.join(&path) };
    let display_path = absolute.strip_prefix(root).map(Path::to_path_buf).unwrap_or(path);
    ProjectProblem { path: display_path.to_string_lossy().replace('\\', "/"), line, column, severity, message: message.trim().into(), check: check.into() }
}

fn split_location(value: &str) -> Option<(&str, u32, u32)> {
    let (path, column) = value.rsplit_once(':')?;
    let (path, line) = path.rsplit_once(':')?;
    Some((path, line.parse().ok()?, column.parse().ok()?))
}

fn parse_php(check: &str, output: &str, root: &Path) -> Vec<ProjectProblem> {
    output.lines().filter_map(|line| {
        let line = line.trim().strip_prefix("PHP ").unwrap_or(line.trim());
        if !line.contains("Parse error:") && !line.contains("Fatal error:") { return None; }
        let (message, rest) = line.split_once(" in ")?;
        let (path, number) = rest.rsplit_once(" on line ")?;
        Some(problem(root, path.trim_matches('\''), number.parse().ok()?, 1, ProblemLevel::Error, message, check))
    }).collect()
}

fn parse_node(check: &str, output: &str, root: &Path) -> Vec<ProjectProblem> {
    let lines: Vec<_> = output.lines().collect();
    let Some((path, line_number)) = lines.iter().find_map(|line| line.trim().rsplit_once(':').and_then(|(path, line)| Some((path, line.parse::<u32>().ok()?)))) else { return Vec::new() };
    let message = lines.iter().find(|line| line.trim().contains("Error:")).map(|line| line.trim()).unwrap_or("SyntaxError");
    vec![problem(root, path, line_number, 1, ProblemLevel::Error, message, check)]
}

fn parse_json(check: &str, output: &str, root: &Path) -> Vec<ProjectProblem> {
    output.lines().filter_map(|line| { let (path, message) = line.split_once(": ")?; Some(problem(root, path, 1, 1, ProblemLevel::Error, message, check)) }).collect()
}

fn parse_eslint(check: &str, output: &str, root: &Path) -> Vec<ProjectProblem> {
    let mut current_path = None;
    let mut problems = Vec::new();
    for line in output.lines() {
        let trimmed = line.trim();
        if let Some((path, line_number, column)) = split_location(trimmed.split_once(": ").map_or(trimmed, |(head, _)| head)) {
            let tail = trimmed.split_once(": ").map_or("", |(_, tail)| tail);
            let severity = if tail.contains("warning") { ProblemLevel::Warning } else { ProblemLevel::Error };
            let message = tail.split(" [").next().unwrap_or(tail);
            problems.push(problem(root, path, line_number, column, severity, message, check));
        } else if let Some((position, severity, message)) = parse_eslint_stylish_line(trimmed) {
            if let Some(path) = current_path.as_deref() {
                problems.push(problem(root, path, position.0, position.1, severity, &message, check));
            }
        } else if !trimmed.is_empty() && !trimmed.starts_with('✖') && !trimmed.starts_with("─") {
            current_path = Some(trimmed.to_string());
        }
    }
    problems
}

fn parse_eslint_stylish_line(line: &str) -> Option<((u32, u32), ProblemLevel, String)> {
    let mut parts = line.split_whitespace();
    let position = parts.next()?.split_once(':')?;
    let line_number = position.0.parse().ok()?;
    let column = position.1.parse().ok()?;
    let severity = match parts.next()? { "error" => ProblemLevel::Error, "warning" => ProblemLevel::Warning, _ => return None };
    let message = parts.collect::<Vec<_>>().join(" ");
    Some(((line_number, column), severity, message))
}

fn parse_tsc(check: &str, output: &str, root: &Path) -> Vec<ProjectProblem> {
    output.lines().filter_map(|line| {
        let (path, detail) = line.split_once('(')?;
        let (position, message) = detail.split_once("): ")?;
        let (line_number, column) = position.split_once(',')?;
        Some(problem(root, path, line_number.parse().ok()?, column.parse().ok()?, ProblemLevel::Error, message, check))
    }).collect()
}

fn parse_rust(check: &str, output: &str, root: &Path) -> Vec<ProjectProblem> {
    output.lines().filter_map(|line| {
        let (location, message) = line.split_once(": ")?;
        let (path, line_number, column) = split_location(location)?;
        let (severity, message) = if let Some(message) = message.strip_prefix("error") { (ProblemLevel::Error, message) } else if let Some(message) = message.strip_prefix("warning") { (ProblemLevel::Warning, message) } else { return None };
        let message = message.split_once("]: ").map_or(message.trim_start_matches(':').trim(), |(_, message)| message);
        Some(problem(root, path, line_number, column, severity, message, check))
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_tool_outputs_and_keeps_external_paths() {
        let root = Path::new("C:/work/project");
        let cases = [
            ("php -l", "PHP Parse error: syntax error in C:\\work\\project\\a.php on line 12", 12),
            ("node --check", "C:\\work\\project\\a.js:4\nconst = ;\n      ^\n\nSyntaxError: bad token", 4),
            ("eslint", "C:/work/project/a.js:12:5: Unexpected x [Error/rule]", 12),
            ("eslint", "C:\\work\\project\\a.js\n  12:5  error  Unexpected x  no-undef", 12),
            ("tsc", "C:\\work\\project\\a.ts(3,4): error TS1000: Bad", 3),
            ("cargo check", "C:\\work\\project\\src\\main.rs:10:5: error[E0425]: message", 10),
            ("rustc", "src\\main.rs:10:5: warning: message", 10),
            ("php -l", "Parse error: bad in D:\\outside\\a.php on line 7", 7),
        ];
        for (command, output, line) in cases {
            let problems = parse_check_output("check caller", command, output, root);
            assert_eq!(problems.len(), 1, "{command}: {output}");
            assert_eq!(problems[0].line, line);
            assert_eq!(problems[0].check, "check caller");
        }
        assert_eq!(parse_check_output("x", "cargo check", "garbage", root).len(), 0);
    }
}
