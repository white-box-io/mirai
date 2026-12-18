use serde_json::json;

use super::edit::replace_text;
use super::test_support::TestDir;
use super::{ToolRegistry, edit, glob, grep, read, shell, write};

#[::core::prelude::v1::test]
fn replace_text_needs_exactly_one_match() {
    assert_eq!(replace_text("a b a", "b", "c", false).unwrap(), "a c a");
    assert!(replace_text("a b a", "a", "c", false).unwrap_err().contains("2 places"));
    assert!(replace_text("a b a", "z", "c", false).unwrap_err().contains("not found"));
    assert_eq!(replace_text("a b a", "a", "c", true).unwrap(), "c b c");
    assert!(replace_text("abc", "", "c", false).is_err());
}

#[tokio::test(flavor = "current_thread")]
async fn read_numbers_lines_and_honours_offset() {
    let dir = TestDir::new();
    dir.write_file("a.txt", "one\ntwo\nthree\n");
    let all = read::run(json!({"path": "a.txt"}), &dir.ctx).await;
    assert!(!all.is_error);
    assert!(all.text.contains("     2\ttwo"));
    let part = read::run(json!({"path": "a.txt", "offset": 3, "limit": 1}), &dir.ctx).await;
    assert!(part.text.contains("     3\tthree"));
    assert!(!part.text.contains("two"));
}

#[tokio::test(flavor = "current_thread")]
async fn read_caps_long_files_with_a_note() {
    let dir = TestDir::new();
    let long_file = (1..=2500).map(|number| format!("line {number}\n")).collect::<String>();
    dir.write_file("long.txt", &long_file);
    let output = read::run(json!({"path": "long.txt"}), &dir.ctx).await;
    assert!(output.text.contains("[showing lines 1-2000 of 2500; use offset=2001"));
}

#[tokio::test(flavor = "current_thread")]
async fn an_unchanged_reread_answers_unchanged_until_the_file_changes() {
    let dir = TestDir::new();
    dir.write_file("a.txt", "one\ntwo\n");
    let first = read::run(json!({"path": "a.txt"}), &dir.ctx).await;
    assert!(first.text.contains("     1\tone"));
    let again = read::run(json!({"path": "a.txt"}), &dir.ctx).await;
    assert!(again.text.starts_with("Unchanged since you read"), "{}", again.text);
    let forced = read::run(json!({"path": "a.txt", "force": true}), &dir.ctx).await;
    assert!(forced.text.contains("     2\ttwo"));
    let other_lines = read::run(json!({"path": "a.txt", "offset": 2}), &dir.ctx).await;
    assert!(other_lines.text.contains("     2\ttwo"));
    dir.write_file("a.txt", "one\nTWO\n");
    let changed = read::run(json!({"path": "a.txt"}), &dir.ctx).await;
    assert!(changed.text.contains("     2\tTWO"));
}

#[tokio::test(flavor = "current_thread")]
async fn read_missing_file_is_an_error() {
    let dir = TestDir::new();
    let output = read::run(json!({"path": "nope.txt"}), &dir.ctx).await;
    assert!(output.is_error);
}

#[tokio::test(flavor = "current_thread")]
async fn write_creates_folders_and_accepts_absolute_paths() {
    let dir = TestDir::new();
    let relative = write::run(json!({"path": "deep/er/file.txt", "content": "hi"}), &dir.ctx).await;
    assert!(!relative.is_error);
    assert_eq!(std::fs::read_to_string(dir.path.join("deep/er/file.txt")).unwrap(), "hi");
    let absolute_path = dir.path.join("abs.txt");
    let absolute = write::run(json!({"path": absolute_path.to_string_lossy(), "content": "x"}), &dir.ctx).await;
    assert!(!absolute.is_error);
    assert!(absolute_path.is_file());
}

#[tokio::test(flavor = "current_thread")]
async fn edit_changes_file_only_on_unique_match() {
    let dir = TestDir::new();
    dir.write_file("f.txt", "alpha beta alpha");
    let ambiguous = edit::run(json!({"path": "f.txt", "old_text": "alpha", "new_text": "z"}), &dir.ctx).await;
    assert!(ambiguous.is_error);
    assert_eq!(std::fs::read_to_string(dir.path.join("f.txt")).unwrap(), "alpha beta alpha");
    let unique = edit::run(json!({"path": "f.txt", "old_text": "beta", "new_text": "gamma"}), &dir.ctx).await;
    assert!(!unique.is_error);
    assert_eq!(std::fs::read_to_string(dir.path.join("f.txt")).unwrap(), "alpha gamma alpha");
}

#[tokio::test(flavor = "current_thread")]
async fn grep_finds_matches_and_skips_ignored_folders() {
    let dir = TestDir::new();
    dir.write_file("src/main.rs", "fn main() {}\nlet needle = 1;\n");
    dir.write_file("node_modules/pkg/index.js", "needle");
    dir.write_file("notes.md", "needle in notes");
    let all = grep::run(json!({"pattern": "needle"}), &dir.ctx).await;
    assert!(all.text.contains("src/main.rs:2:let needle = 1;"));
    assert!(all.text.contains("notes.md:1:"));
    assert!(!all.text.contains("node_modules"));
    let only_rust = grep::run(json!({"pattern": "needle", "glob": "*.rs"}), &dir.ctx).await;
    assert!(only_rust.text.contains("main.rs"));
    assert!(!only_rust.text.contains("notes.md"));
    let bad = grep::run(json!({"pattern": "("}), &dir.ctx).await;
    assert!(bad.is_error);
}

#[tokio::test(flavor = "current_thread")]
async fn glob_lists_matching_files() {
    let dir = TestDir::new();
    dir.write_file("a/one.rs", "");
    dir.write_file("b/two.rs", "");
    dir.write_file("b/three.txt", "");
    let output = glob::run(json!({"pattern": "**/*.rs"}), &dir.ctx).await;
    assert_eq!(output.text, "a/one.rs\nb/two.rs");
    let none = glob::run(json!({"pattern": "*.zzz"}), &dir.ctx).await;
    assert_eq!(none.text, "no files matched");
}

#[tokio::test(flavor = "current_thread")]
async fn shell_runs_in_cwd_and_reports_exit_code() {
    let dir = TestDir::new();
    let ok = shell::run(json!({"command": "echo hello"}), &dir.ctx).await;
    assert!(!ok.is_error);
    assert!(ok.text.contains("hello"));
    let failed = shell::run(json!({"command": "exit 3"}), &dir.ctx).await;
    assert!(failed.is_error);
    assert!(failed.text.contains("[exit code 3]"));
}

#[tokio::test(flavor = "current_thread")]
async fn shell_stops_when_cancelled() {
    let dir = TestDir::new();
    let sender = dir.cancel_sender.clone();
    let canceller = tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        let _ = sender.send(true);
    });
    let output = shell::run(json!({"command": "sleep 20"}), &dir.ctx).await;
    canceller.await.unwrap();
    assert!(output.is_error);
    assert!(output.text.contains("cancelled"));
}

#[tokio::test(flavor = "current_thread")]
async fn registry_lists_six_tools_and_rejects_unknown() {
    let dir = TestDir::new();
    let registry = ToolRegistry::new();
    let names: Vec<String> = registry.specs().into_iter().map(|spec| spec.name).collect();
    assert_eq!(names, ["read", "write", "edit", "grep", "glob", "shell"]);
    let unknown = registry.run("fly", json!({}), &dir.ctx).await;
    assert!(unknown.is_error);
}
