//! JS/TS test discovery: detect vitest or jest from package.json, scan *.test.* / *.spec.*.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::discovery::{empty_file_node, relative_path, sorted_entries};
use crate::model::{TestKind, TestNode};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum JsRunner {
    Vitest,
    Jest,
}

impl JsRunner {
    pub(crate) fn binary_name(self) -> &'static str {
        match self {
            JsRunner::Vitest => "vitest",
            JsRunner::Jest => "jest",
        }
    }
}

pub(crate) fn test_id(rel_file: &str, ancestors: &[String], title: &str) -> String {
    format!("js:{rel_file}::{}::{title}", ancestors.join(" > "))
}

fn suite_id(rel_file: &str, ancestors: &[String]) -> String {
    format!("js-suite:{rel_file}::{}", ancestors.join(" > "))
}

fn file_id(rel_file: &str) -> String {
    format!("js-file:{rel_file}")
}

pub(crate) fn detect_runner(root: &Path) -> Option<JsRunner> {
    let text = fs::read_to_string(root.join("package.json")).ok()?;
    let value: Value = serde_json::from_str(&text).ok()?;
    let has = |name: &str| -> bool {
        ["dependencies", "devDependencies"]
            .iter()
            .any(|section| value.get(section).and_then(|deps| deps.get(name)).is_some())
    };
    if has("vitest") {
        Some(JsRunner::Vitest)
    } else if has("jest") {
        Some(JsRunner::Jest)
    } else {
        None
    }
}

pub(crate) fn discover(root: &Path) -> Vec<TestNode> {
    let mut files = Vec::new();
    collect_test_files(root, &mut files);
    files.sort();
    let mut nodes = Vec::new();
    for path in files {
        let Ok(source) = fs::read_to_string(&path) else { continue };
        let items = scan_source(&source);
        if items.is_empty() {
            continue;
        }
        let rel_file = relative_path(root, &path.to_string_lossy());
        let children = convert_items(&rel_file, items, &mut Vec::new());
        if children.is_empty() {
            continue;
        }
        nodes.push(empty_file_node(&file_id(&rel_file), &rel_file, children));
    }
    nodes
}

fn collect_test_files(dir: &Path, files: &mut Vec<PathBuf>) {
    for path in sorted_entries(dir) {
        let Some(name) = path.file_name().map(|n| n.to_string_lossy().into_owned()) else {
            continue;
        };
        if path.is_dir() {
            if is_skipped_dir(&name) {
                continue;
            }
            collect_test_files(&path, files);
        } else {
            let lower = name.to_lowercase();
            let is_test = lower.contains(".test.") || lower.contains(".spec.");
            if is_test {
                files.push(path);
            }
        }
    }
}

fn is_skipped_dir(name: &str) -> bool {
    matches!(
        name,
        "node_modules" | "target" | "dist" | "build" | "vendor" | "coverage" | ".git" | ".next" | "out"
    ) || name.starts_with('.')
}

#[derive(Debug)]
enum Item {
    Suite(Suite),
    Test { name: String, line: u32 },
}

#[derive(Debug)]
struct Suite {
    label: String,
    line: u32,
    items: Vec<Item>,
}

struct OpenSuite {
    label: String,
    line: u32,
    parent_depth: usize,
    items: Vec<Item>,
}

fn scan_source(source: &str) -> Vec<Item> {
    let mut roots: Vec<Item> = Vec::new();
    let mut open: Vec<OpenSuite> = Vec::new();
    let mut depth: usize = 0;
    let mut line: u32 = 1;
    let bytes = source.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let byte = bytes[i];
        if byte == b'\n' {
            line += 1;
            i += 1;
            continue;
        }
        if byte == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if byte == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                if bytes[i] == b'\n' {
                    line += 1;
                }
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            continue;
        }
        if byte == b'\'' || byte == b'"' || byte == b'`' {
            i = skip_string(bytes, i, &mut line);
            continue;
        }
        if byte == b'{' {
            depth += 1;
            i += 1;
            continue;
        }
        if byte == b'}' {
            depth = depth.saturating_sub(1);
            while let Some(top) = open.last() {
                if depth <= top.parent_depth {
                    let finished = open.pop().unwrap();
                    let item = Item::Suite(Suite {
                        label: finished.label,
                        line: finished.line,
                        items: finished.items,
                    });
                    match open.last_mut() {
                        Some(parent) => parent.items.push(item),
                        None => roots.push(item),
                    }
                } else {
                    break;
                }
            }
            i += 1;
            continue;
        }
        if byte.is_ascii_alphabetic() || byte == b'_' || byte == b'$' {
            let start = i;
            i += 1;
            while i < bytes.len()
                && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'$')
            {
                i += 1;
            }
            let word = &source[start..i];
            if matches!(word, "describe" | "test" | "it") {
                if let Some(name) = parse_call_name(source, i) {
                    if word == "describe" {
                        open.push(OpenSuite {
                            label: name,
                            line,
                            parent_depth: depth,
                            items: Vec::new(),
                        });
                    } else {
                        let item = Item::Test { name, line };
                        match open.last_mut() {
                            Some(parent) => parent.items.push(item),
                            None => roots.push(item),
                        }
                    }
                }
            }
            continue;
        }
        i += 1;
    }
    while let Some(finished) = open.pop() {
        let item = Item::Suite(Suite {
            label: finished.label,
            line: finished.line,
            items: finished.items,
        });
        match open.last_mut() {
            Some(parent) => parent.items.push(item),
            None => roots.push(item),
        }
    }
    roots
}

fn skip_string(bytes: &[u8], start: usize, line: &mut u32) -> usize {
    let quote = bytes[start];
    let mut i = start + 1;
    while i < bytes.len() {
        let byte = bytes[i];
        if byte == b'\\' {
            if i + 1 < bytes.len() && bytes[i + 1] == b'\n' {
                *line += 1;
            }
            i += 2;
            continue;
        }
        if byte == b'\n' {
            *line += 1;
        }
        i += 1;
        if byte == quote {
            break;
        }
    }
    i.min(bytes.len())
}

fn parse_call_name(source: &str, mut i: usize) -> Option<String> {
    let bytes = source.as_bytes();
    loop {
        let mut probe = i;
        while probe < bytes.len() && bytes[probe].is_ascii_whitespace() {
            probe += 1;
        }
        if probe < bytes.len() && bytes[probe] == b'.' {
            probe += 1;
            while probe < bytes.len() && bytes[probe].is_ascii_whitespace() {
                probe += 1;
            }
            while probe < bytes.len()
                && (bytes[probe].is_ascii_alphanumeric() || bytes[probe] == b'_' || bytes[probe] == b'$')
            {
                probe += 1;
            }
            i = probe;
            continue;
        }
        i = probe;
        break;
    }
    if i >= bytes.len() || bytes[i] != b'(' {
        return None;
    }
    i += 1;
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    if i >= bytes.len() {
        return None;
    }
    let quote = bytes[i];
    if quote != b'\'' && quote != b'"' && quote != b'`' {
        return None;
    }
    i += 1;
    let mut name = String::new();
    while i < bytes.len() {
        let byte = bytes[i];
        if byte == b'\\' && i + 1 < bytes.len() {
            let next = bytes[i + 1];
            name.push(next as char);
            i += 2;
            continue;
        }
        if byte == quote {
            break;
        }
        if byte == b'\n' {
            break;
        }
        let ch = source[i..].chars().next()?;
        name.push(ch);
        i += ch.len_utf8();
    }
    if name.is_empty() { None } else { Some(name) }
}

fn convert_items(rel_file: &str, items: Vec<Item>, ancestors: &mut Vec<String>) -> Vec<TestNode> {
    items
        .into_iter()
        .map(|item| match item {
            Item::Suite(suite) => {
                ancestors.push(suite.label.clone());
                let full = ancestors.clone();
                let children = convert_items(rel_file, suite.items, ancestors);
                ancestors.pop();
                TestNode::new(suite_id(rel_file, &full), suite.label, TestKind::Suite)
                    .with_file(rel_file, Some(suite.line))
                    .with_children(children)
            }
            Item::Test { name, line } => {
                let id = test_id(rel_file, ancestors, &name);
                TestNode::new(id, name, TestKind::Test).with_file(rel_file, Some(line))
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scans_describes_and_tests_with_lines() {
        let source = "describe(\"math\", () => {\n  it(\"adds\", () => {\n    expect(1 + 1).toBe(2);\n  });\n\n  test.skip('skips', () => {});\n});\n\ntest(\"top\", () => {});\n";
        let items = scan_source(source);
        assert_eq!(items.len(), 2);
        match &items[0] {
            Item::Suite(suite) => {
                assert_eq!(suite.label, "math");
                assert_eq!(suite.line, 1);
                assert_eq!(suite.items.len(), 2);
                match &suite.items[0] {
                    Item::Test { name, line } => {
                        assert_eq!(name, "adds");
                        assert_eq!(*line, 2);
                    }
                    _ => panic!("expected test"),
                }
            }
            _ => panic!("expected suite"),
        }
        let children = convert_items("a.test.js", items, &mut Vec::new());
        assert_eq!(children[0].children[0].id, "js:a.test.js::math::adds");
        assert_eq!(children[1].id, "js:a.test.js::::top");
    }

    #[test]
    fn detects_runner_from_package_json() {
        let dir = std::env::temp_dir().join(format!("mirai-tr-detect-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        fs::write(dir.join("package.json"), r#"{"devDependencies":{"vitest":"^1"}}"#).unwrap();
        assert_eq!(detect_runner(&dir), Some(JsRunner::Vitest));
        let _ = fs::remove_dir_all(&dir);
    }
}
