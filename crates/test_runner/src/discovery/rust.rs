//! Rust test discovery via `cargo test --workspace -- --list --format terse`, attributed to
//! package/target using cargo metadata. Results and metadata are cached by Cargo.lock mtime.

use std::collections::HashSet;
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::UNIX_EPOCH;

use serde_json::{Value, json};

use crate::job::configure_cargo_command;
use crate::model::{TestKind, TestNode};

pub(crate) use crate::discovery::rust_targets::{RustTarget, TargetMap, test_id};

fn package_suite_id(package: &str) -> String {
    format!("rust-suite:{package}")
}

fn module_suite_id(target: &RustTarget, module_path: &str) -> String {
    format!(
        "rust-suite:{}:{}:{}:{}",
        target.package, target.kind, target.name, module_path
    )
}

pub(crate) fn present(root: &Path) -> bool {
    root.join("Cargo.toml").is_file()
}

#[derive(Clone, Debug)]
struct TestEntry {
    target: RustTarget,
    test_path: String,
}

struct CacheData {
    metadata: Value,
    entries: Vec<TestEntry>,
}

fn cache_path(root: &Path) -> PathBuf {
    root.join("target").join("test_runner").join("rust-tests.json")
}

fn lock_mtime_key(root: &Path) -> Option<String> {
    let meta = fs::metadata(root.join("Cargo.lock")).ok()?;
    let modified = meta.modified().ok()?;
    let nanos = modified.duration_since(UNIX_EPOCH).ok()?.as_nanos();
    Some(nanos.to_string())
}

/// Discover Rust tests. `refresh` ignores and rewrites the cached list/metadata.
pub(crate) fn discover(root: &Path, refresh: bool) -> Result<Vec<TestNode>, Vec<String>> {
    let cache = cache_path(root);
    if !refresh {
        if let Some(key) = lock_mtime_key(root) {
            if let Some(data) = read_cache(&cache, &key) {
                return Ok(build_tree(&data.entries));
            }
        }
    }
    let (metadata, entries) = run_cargo_list(root)?;
    if let Some(key) = lock_mtime_key(root) {
        write_cache(&cache, &key, &metadata, &entries);
    }
    Ok(build_tree(&entries))
}

/// Target map for parsing run output; reuses cached metadata when present.
pub(crate) fn load_target_map(root: &Path) -> TargetMap {
    if let Some(key) = lock_mtime_key(root) {
        if let Some(data) = read_cache(&cache_path(root), &key) {
            return TargetMap::from_metadata(&data.metadata);
        }
    }
    match run_metadata(root) {
        Ok(metadata) => TargetMap::from_metadata(&metadata),
        Err(_) => TargetMap::default(),
    }
}

fn read_cache(path: &Path, key: &str) -> Option<CacheData> {
    let text = fs::read_to_string(path).ok()?;
    let value: Value = serde_json::from_str(&text).ok()?;
    if value.get("key")?.as_str()? != key {
        return None;
    }
    let metadata = value.get("metadata")?.clone();
    if !metadata.is_object() {
        return None;
    }
    let test_values = value.get("tests")?.as_array()?;
    let mut entries = Vec::with_capacity(test_values.len());
    for item in test_values {
        entries.push(TestEntry {
            target: RustTarget {
                package: item.get("package")?.as_str()?.to_string(),
                kind: item.get("kind")?.as_str()?.to_string(),
                name: item.get("target")?.as_str()?.to_string(),
            },
            test_path: item.get("path")?.as_str()?.to_string(),
        });
    }
    Some(CacheData { metadata, entries })
}

fn write_cache(path: &Path, key: &str, metadata: &Value, entries: &[TestEntry]) {
    let Some(parent) = path.parent() else { return };
    if fs::create_dir_all(parent).is_err() {
        return;
    }
    let tests: Vec<Value> = entries
        .iter()
        .map(|entry| {
            json!({
                "package": entry.target.package,
                "kind": entry.target.kind,
                "target": entry.target.name,
                "path": entry.test_path,
            })
        })
        .collect();
    let value = json!({ "key": key, "metadata": metadata, "tests": tests });
    let _ = fs::write(path, value.to_string());
}

fn run_cargo_list(root: &Path) -> Result<(Value, Vec<TestEntry>), Vec<String>> {
    let mut command = Command::new("cargo");
    command
        .args(["test", "--workspace", "--", "--list", "--format", "terse"])
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("CARGO_TERM_COLOR", "never")
        .env("NO_COLOR", "1");
    configure_cargo_command(&mut command);
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => return Err(vec![format!("failed to start cargo: {error}")]),
    };
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let (line_tx, line_rx) = mpsc::channel::<(bool, String)>();
    let stdout_thread = stdout.map(|pipe| {
        let tx = line_tx.clone();
        thread::spawn(move || read_lines(pipe, true, tx))
    });
    let stderr_thread = stderr.map(|pipe| {
        let tx = line_tx.clone();
        thread::spawn(move || read_lines(pipe, false, tx))
    });
    drop(line_tx);
    let mut lines = Vec::new();
    while let Ok(item) = line_rx.recv() {
        lines.push(item);
    }
    if let Some(handle) = stdout_thread {
        let _ = handle.join();
    }
    if let Some(handle) = stderr_thread {
        let _ = handle.join();
    }
    let success = child.wait().map(|status| status.success()).unwrap_or(false);
    if !success {
        let stderr_lines: Vec<String> = lines
            .iter()
            .filter(|(is_stdout, _)| !is_stdout)
            .map(|(_, line)| line.clone())
            .collect();
        let source = if stderr_lines.iter().any(|line| !line.trim().is_empty()) {
            stderr_lines
        } else {
            lines.into_iter().map(|(_, line)| line).collect()
        };
        let mut problems = tail_lines(source, 40);
        if problems.is_empty() {
            problems.push("cargo test -- --list failed".to_string());
        }
        return Err(problems);
    }
    let metadata = run_metadata(root)?;
    let entries = parse_listing(&lines, &metadata);
    Ok((metadata, entries))
}

fn run_metadata(root: &Path) -> Result<Value, Vec<String>> {
    let mut command = Command::new("cargo");
    command
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("CARGO_TERM_COLOR", "never")
        .env("NO_COLOR", "1");
    configure_cargo_command(&mut command);
    let output = command
        .output()
        .map_err(|error| vec![format!("failed to start cargo metadata: {error}")])?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let mut problems = tail_lines(lines_from_text(&stderr), 40);
        if problems.is_empty() {
            problems.push("cargo metadata failed".to_string());
        }
        return Err(problems);
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    serde_json::from_str(&stdout).map_err(|error| vec![format!("cargo metadata JSON: {error}")])
}

fn lines_from_text(text: &str) -> Vec<String> {
    text.lines().map(|line| line.trim_end_matches('\r').to_string()).collect()
}

fn read_lines<R: Read>(reader: R, is_stdout: bool, tx: mpsc::Sender<(bool, String)>) {
    let mut reader = BufReader::new(reader);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match reader.read_until(b'\n', &mut buf) {
            Ok(0) => break,
            Ok(_) => {
                while matches!(buf.last(), Some(b'\n' | b'\r')) {
                    buf.pop();
                }
                let line = String::from_utf8_lossy(&buf).into_owned();
                if tx.send((is_stdout, line)).is_err() {
                    break;
                }
            }
            Err(_) => break,
        }
    }
}

fn tail_lines(lines: Vec<String>, max: usize) -> Vec<String> {
    let mut lines = lines;
    while lines.last().map(|line| line.trim().is_empty()).unwrap_or(false) {
        lines.pop();
    }
    if lines.len() > max {
        lines.split_off(lines.len() - max)
    } else {
        lines
    }
}

fn parse_terse_name(line: &str) -> Option<String> {
    let line = line.trim();
    if line.is_empty() {
        return None;
    }
    if let Some(name) = line.strip_suffix(": test") {
        let name = name.trim();
        return if name.is_empty() { None } else { Some(name.to_string()) };
    }
    if line.ends_with(": benchmark") || line.contains(": ") {
        return None;
    }
    Some(line.to_string())
}

fn parse_listing(lines: &[(bool, String)], metadata: &Value) -> Vec<TestEntry> {
    let map = TargetMap::from_metadata(metadata);
    let mut entries = Vec::new();
    let mut seen: HashSet<(String, String, String, String)> = HashSet::new();
    let mut current: Option<RustTarget> = None;
    for (is_stdout, line) in lines {
        if let Some(target) = map.resolve_line(line) {
            current = Some(target);
            continue;
        }
        if !is_stdout {
            continue;
        }
        let Some(name) = parse_terse_name(line) else { continue };
        let Some(target) = current.as_ref() else { continue };
        let key = (
            target.package.clone(),
            target.kind.clone(),
            target.name.clone(),
            name.clone(),
        );
        if seen.insert(key) {
            entries.push(TestEntry {
                target: target.clone(),
                test_path: name,
            });
        }
    }
    entries
}

struct Builder {
    id: String,
    label: String,
    kind: TestKind,
    children: Vec<Builder>,
}

impl Builder {
    fn into_node(self) -> TestNode {
        let children = self.children.into_iter().map(Builder::into_node).collect();
        TestNode::new(self.id, self.label, self.kind).with_children(children)
    }
}

fn build_tree(entries: &[TestEntry]) -> Vec<TestNode> {
    let mut roots: Vec<Builder> = Vec::new();
    for entry in entries {
        let pkg_id = package_suite_id(&entry.target.package);
        let pkg_index = match roots.iter().position(|node| node.id == pkg_id) {
            Some(index) => index,
            None => {
                roots.push(Builder {
                    id: pkg_id,
                    label: entry.target.package.clone(),
                    kind: TestKind::Suite,
                    children: Vec::new(),
                });
                roots.len() - 1
            }
        };
        let parts: Vec<&str> = entry.test_path.split("::").collect();
        insert_entry(
            &mut roots[pkg_index].children,
            &parts,
            &entry.target,
            &entry.test_path,
            "",
        );
    }
    roots.into_iter().map(Builder::into_node).collect()
}

fn insert_entry(
    nodes: &mut Vec<Builder>,
    parts: &[&str],
    target: &RustTarget,
    full_path: &str,
    module_prefix: &str,
) {
    if parts.len() == 1 {
        let id = test_id(target, full_path);
        if !nodes.iter().any(|node| node.id == id) {
            nodes.push(Builder {
                id,
                label: parts[0].to_string(),
                kind: TestKind::Test,
                children: Vec::new(),
            });
        }
        return;
    }
    let first = parts[0];
    let module_path = if module_prefix.is_empty() {
        first.to_string()
    } else {
        format!("{module_prefix}::{first}")
    };
    let suite_id = module_suite_id(target, &module_path);
    let index = match nodes.iter().position(|node| node.id == suite_id) {
        Some(index) => index,
        None => {
            nodes.push(Builder {
                id: suite_id,
                label: first.to_string(),
                kind: TestKind::Suite,
                children: Vec::new(),
            });
            nodes.len() - 1
        }
    };
    insert_entry(
        &mut nodes[index].children,
        &parts[1..],
        target,
        full_path,
        &module_path,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn two_crate_metadata() -> Value {
        json!({
            "packages": [
                {
                    "name": "a",
                    "manifest_path": "C:/ws/a/Cargo.toml",
                    "targets": [
                        {"name": "a", "kind": ["lib"], "src_path": "C:/ws/a/src/lib.rs"},
                        {"name": "pty", "kind": ["test"], "src_path": "C:/ws/a/tests/pty.rs"}
                    ]
                },
                {
                    "name": "b",
                    "manifest_path": "C:/ws/b/Cargo.toml",
                    "targets": [
                        {"name": "b", "kind": ["lib"], "src_path": "C:/ws/b/src/lib.rs"}
                    ]
                }
            ]
        })
    }

    #[test]
    fn same_test_name_in_two_crates_gets_distinct_ids() {
        let lines = vec![
            (
                false,
                "     Running unittests src\\lib.rs (target\\debug\\deps\\a-1a2b3c4d5e6f7890.exe)"
                    .to_string(),
            ),
            (true, "tests::same: test".to_string()),
            (true, "tests::only_a: test".to_string()),
            (
                false,
                "     Running tests\\pty.rs (target\\debug\\deps\\pty-abcdef0123456789.exe)".to_string(),
            ),
            (true, "integration_same: test".to_string()),
            (
                false,
                "     Running unittests src\\lib.rs (target\\debug\\deps\\b-0f1e2d3c4b5a6978.exe)"
                    .to_string(),
            ),
            (true, "tests::same: test".to_string()),
        ];
        let metadata = two_crate_metadata();
        let entries = parse_listing(&lines, &metadata);
        assert_eq!(entries.len(), 4);
        let ids: Vec<String> = entries.iter().map(|e| test_id(&e.target, &e.test_path)).collect();
        assert!(ids.contains(&"rust:a:lib:a:tests::same".to_string()));
        assert!(ids.contains(&"rust:b:lib:b:tests::same".to_string()));
        assert!(ids.contains(&"rust:a:test:pty:integration_same".to_string()));
        let roots = build_tree(&entries);
        assert_eq!(roots.len(), 2);
        assert_eq!(roots[0].label, "a");
        assert_eq!(roots[1].label, "b");
        assert_eq!(roots[0].children.len(), 2);
        assert_eq!(roots[1].children[0].children[0].id, "rust:b:lib:b:tests::same");
    }

    #[test]
    fn tail_lines_keeps_last_n() {
        let lines: Vec<String> = (0..50).map(|index| format!("line {index}")).collect();
        let tail = tail_lines(lines, 40);
        assert_eq!(tail.len(), 40);
        assert_eq!(tail[0], "line 10");
        assert_eq!(tail[39], "line 49");
    }
}
