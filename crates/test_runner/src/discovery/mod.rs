//! Discover test trees per tool: Rust (cargo list + cache), PHP (PHPUnit XML or scan), JS (scan).

pub(crate) mod js;
pub(crate) mod php;
pub(crate) mod rust;
pub(crate) mod rust_targets;

use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::model::{TestKind, TestNode, TestState};

/// Discovery result: the test tree plus any tool problems (for example cargo build errors).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Discovery {
    pub nodes: Vec<TestNode>,
    pub problems: Vec<String>,
}

/// Discover all tests in a project root, using the cached Rust listing when valid.
pub fn discover(root: &Path) -> Discovery {
    discover_with(root, false)
}

/// Discover all tests, ignoring and rewriting the Rust listing cache.
pub fn discover_fresh(root: &Path) -> Discovery {
    discover_with(root, true)
}

fn discover_with(root: &Path, refresh: bool) -> Discovery {
    let mut nodes = Vec::new();
    let mut problems = Vec::new();
    if rust::present(root) {
        match rust::discover(root, refresh) {
            Ok(mut rust_nodes) => nodes.append(&mut rust_nodes),
            Err(mut rust_problems) => problems.append(&mut rust_problems),
        }
    }
    if php::present(root) {
        nodes.extend(php::discover(root));
    }
    if js::detect_runner(root).is_some() {
        nodes.extend(js::discover(root));
    }
    Discovery { nodes, problems }
}

/// Path relative to `root` with forward slashes; leaves unrelated paths normalized.
pub(crate) fn relative_path(root: &Path, raw: &str) -> String {
    let cleaned = raw.replace('\\', "/");
    let root_text = root.to_string_lossy().replace('\\', "/");
    let root_trimmed = root_text.trim_end_matches('/');
    if !root_trimmed.is_empty()
        && cleaned.len() > root_trimmed.len()
        && cleaned[..root_trimmed.len()].eq_ignore_ascii_case(root_trimmed)
        && cleaned.as_bytes()[root_trimmed.len()] == b'/'
    {
        return cleaned[root_trimmed.len() + 1..].trim_start_matches("./").to_string();
    }
    let path = Path::new(&cleaned);
    if let Ok(rel) = path.strip_prefix(root) {
        return normalize_rel(rel);
    }
    normalize_rel(path)
}

fn normalize_rel(path: &Path) -> String {
    let mut parts = Vec::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => parts.push(part.to_string_lossy().into_owned()),
            Component::CurDir => {}
            Component::ParentDir => parts.push("..".to_string()),
            Component::RootDir | Component::Prefix(_) => {}
        }
    }
    parts.join("/")
}

/// Directory entries sorted by name; empty on error.
pub(crate) fn sorted_entries(dir: &Path) -> Vec<PathBuf> {
    let Ok(read) = fs::read_dir(dir) else { return Vec::new() };
    let mut paths: Vec<PathBuf> = read.filter_map(|entry| entry.ok().map(|e| e.path())).collect();
    paths.sort();
    paths
}

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

pub(crate) fn temp_file_path(stem: &str) -> PathBuf {
    let count = TEMP_COUNTER.fetch_add(1, Ordering::SeqCst);
    std::env::temp_dir().join(format!("mirai-test-{}-{}-{}.xml", stem, std::process::id(), count))
}

pub(crate) fn empty_file_node(id: &str, rel_file: &str, children: Vec<TestNode>) -> TestNode {
    let mut node = TestNode::new(id, rel_file, TestKind::File).with_file(rel_file, None);
    node.state = TestState::NotRun;
    node.children = children;
    node
}
