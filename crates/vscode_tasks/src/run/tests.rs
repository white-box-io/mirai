// Mirai's own code.
use std::path::{Path, PathBuf};

use super::*;

fn folder() -> PathBuf {
    PathBuf::from("/work/app")
}

#[test]
fn comments_and_trailing_commas_are_read() {
    let text = "{\n // a comment\n \"version\": \"2.0.0\", /* block */\n \"tasks\": [ { \"label\": \"a // not a comment\", \"type\": \"shell\", \"command\": \"echo\", }, ],\n}";
    let (tasks, problems) = parse_tasks(text, &folder());
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].label, "a // not a comment");
}

#[test]
fn a_bad_file_is_a_problem_not_a_panic() {
    let (tasks, problems) = parse_tasks("{ nope", &folder());
    assert!(tasks.is_empty());
    assert_eq!(problems.len(), 1);
}

#[test]
fn variables_are_filled_in() {
    let variables = Variables { workspace_folder: folder(), file: Some(folder().join("src").join("main.rs")) };
    let sep = std::path::MAIN_SEPARATOR;
    assert_eq!(substitute("${workspaceFolderBasename}", &variables), "app");
    assert_eq!(substitute("${fileBasename}", &variables), "main.rs");
    assert_eq!(substitute("${fileBasenameNoExtension}${fileExtname}", &variables), "main.rs");
    assert_eq!(substitute("${relativeFile}", &variables), format!("src{sep}main.rs"));
    assert_eq!(substitute("a${pathSeparator}b${/}c", &variables), format!("a{sep}b{sep}c"));
    assert_eq!(substitute("${unknown} ${input:x}", &variables), "${unknown} ${input:x}");
    assert_eq!(substitute("${env:MIRAI_SURELY_UNSET_VARIABLE}.", &variables), ".");
    assert_eq!(substitute("open ${", &variables), "open ${");
}

#[test]
fn shell_and_process_tasks_become_commands() {
    let text = r#"{ "version": "2.0.0", "tasks": [
        { "label": "build", "type": "shell", "command": "cargo build", "options": { "cwd": "${workspaceFolder}/crates" } },
        { "label": "args", "type": "shell", "command": "echo", "args": ["two words", "x"] },
        { "label": "proc", "type": "process", "command": "cargo", "args": ["test", "${workspaceFolderBasename}"], "options": { "env": { "A": "${workspaceFolderBasename}" } } }
    ] }"#;
    let (tasks, problems) = parse_tasks(text, &folder());
    assert!(problems.is_empty(), "{problems:?}");
    let variables = Variables { workspace_folder: folder(), file: None };
    let build = command_for(&tasks[0], &variables).unwrap();
    assert_eq!(build.display, "cargo build");
    assert_eq!(build.args.last().unwrap(), "cargo build");
    assert_eq!(build.cwd, PathBuf::from("/work/app/crates"));
    let args = command_for(&tasks[1], &variables).unwrap();
    assert_eq!(args.display, "echo \"two words\" x");
    let process = command_for(&tasks[2], &variables).unwrap();
    assert_eq!((process.program.as_str(), process.args.clone()), ("cargo", vec!["test".to_owned(), "app".to_owned()]));
    assert_eq!(process.env, vec![("A".to_owned(), "app".to_owned())]);
}

#[test]
fn the_platform_block_wins() {
    let key = if cfg!(target_os = "windows") { "windows" } else if cfg!(target_os = "macos") { "osx" } else { "linux" };
    let text = format!(r#"{{ "version": "2.0.0", "tasks": [ {{ "label": "x", "type": "shell", "command": "a", "{key}": {{ "command": "b" }} }} ] }}"#);
    let (tasks, _) = parse_tasks(&text, &folder());
    let spec = command_for(&tasks[0], &Variables { workspace_folder: folder(), file: None }).unwrap();
    assert_eq!(spec.display, "b");
}

#[test]
fn dependencies_run_first_once_and_cycles_are_caught() {
    let text = r#"{ "version": "2.0.0", "tasks": [
        { "label": "a", "type": "shell", "command": "a", "dependsOn": ["b", "c"] },
        { "label": "b", "type": "shell", "command": "b", "dependsOn": "c" },
        { "label": "c", "type": "shell", "command": "c" },
        { "label": "loop1", "dependsOn": "loop2" },
        { "label": "loop2", "dependsOn": "loop1" },
        { "label": "missing", "dependsOn": "nope" }
    ] }"#;
    let (tasks, problems) = parse_tasks(text, &folder());
    assert!(problems.is_empty(), "{problems:?}");
    let find = |label: &str| tasks.iter().find(|task| task.label == label).unwrap();
    let order: Vec<&str> = plan(find("a"), &tasks).unwrap().iter().map(|task| task.label.as_str()).collect();
    assert_eq!(order, ["c", "b", "a"]);
    assert!(plan(find("loop1"), &tasks).unwrap_err().contains("depends on itself"));
    assert!(plan(find("missing"), &tasks).unwrap_err().contains("\"nope\""));
    assert!(command_for(find("loop1"), &Variables::default()).is_none());
}

#[test]
fn the_default_build_task_is_found() {
    let text = r#"{ "version": "2.0.0", "tasks": [
        { "label": "one", "type": "shell", "command": "a", "group": "build" },
        { "label": "two", "type": "shell", "command": "b", "group": { "kind": "build", "isDefault": true } },
        { "label": "test", "type": "shell", "command": "c", "group": "test" }
    ] }"#;
    let (tasks, _) = parse_tasks(text, &folder());
    assert_eq!(default_build_task(&tasks).unwrap().label, "two");
    assert_eq!(default_build_task(&tasks[..1]).unwrap().label, "one");
    assert!(default_build_task(&tasks[2..]).is_none());
    let rows = picker_rows(&tasks);
    assert_eq!(rows.iter().filter(|row| row.2).count(), 1);
}

fn run_output(matcher_names: &[&str], output: &str) -> TaskProblems {
    let registry = registry();
    let text = format!(r#"{{ "version": "2.0.0", "tasks": [ {{ "label": "x", "type": "shell", "command": "x", "problemMatcher": {} }} ] }}"#, serde_json::to_string(matcher_names).unwrap());
    let (tasks, _) = parse_tasks(&text, &folder());
    let (matchers, problems) = matchers_for(&tasks[0], &registry, &Variables { workspace_folder: folder(), file: None });
    assert!(problems.is_empty(), "{problems:?}");
    let mut store = TaskProblems::default();
    let mut watcher = OutputWatcher::new(matchers, &store);
    watcher.feed(output, &mut store);
    watcher.finish(&mut store);
    store
}

#[test]
fn rustc_errors_land_in_the_problems() {
    let output = "   Compiling app v0.1.0\r\nwarning: unused variable: `x`\r\n --> src/main.rs:3:9\r\n  |\r\nerror[E0425]: cannot find value `y` in this scope\n  --> src/lib.rs:10:5\n";
    let store = run_output(&["$rustc"], output);
    let files = store.files();
    assert_eq!(files.len(), 2, "{files:?}");
    let lib = files.iter().find(|(path, _)| path.ends_with("lib.rs")).unwrap();
    // autoDetect keeps the path as written when the file is not on disk, as here.
    assert_eq!(lib.0, Path::new("/src/lib.rs"));
    assert_eq!(lib.1[0].line, 9);
    assert_eq!(lib.1[0].column, 4);
    assert!(lib.1[0].is_error());
    assert_eq!(lib.1[0].code.as_deref(), Some("E0425"));
    assert_eq!(lib.1[0].message, "cannot find value `y` in this scope");
    let main = files.iter().find(|(path, _)| path.ends_with("main.rs")).unwrap();
    assert!(main.1[0].is_warning());
    assert_eq!(store.counts(), (1, 1));
}

#[test]
fn tsc_errors_land_in_the_problems() {
    let store = run_output(&["$tsc"], "src/a.ts(4,7): error TS2322: Type 'string' is not assignable to type 'number'.\n");
    let files = store.files();
    assert_eq!(files.len(), 1);
    assert_eq!((files[0].1[0].line, files[0].1[0].column), (3, 6));
    assert_eq!(files[0].1[0].code.as_deref(), Some("2322"));
}

#[test]
fn an_unknown_matcher_is_reported() {
    let registry = registry();
    let (tasks, _) = parse_tasks(r#"{ "version": "2.0.0", "tasks": [ { "label": "x", "type": "shell", "command": "x", "problemMatcher": "$nope" } ] }"#, &folder());
    let (matchers, problems) = matchers_for(&tasks[0], &registry, &Variables::default());
    assert!(matchers.is_empty());
    assert_eq!(problems.len(), 1);
    assert!(registry.get("tsc-watch").is_some_and(|matcher| matcher.watching.is_some()));
    assert!(registry.messages.is_empty(), "{:?}", registry.messages);
}

#[test]
fn a_new_run_clears_the_last_runs_problems() {
    let registry = registry();
    let matcher = registry.get("rustc").unwrap().clone();
    let mut store = TaskProblems::default();
    let mut first = OutputWatcher::new(vec![matcher.clone()], &store);
    first.feed("error: bad\n --> /abs/a.rs:1:1\n", &mut store);
    first.finish(&mut store);
    assert_eq!(store.counts(), (1, 0));
    let mut second = OutputWatcher::new(vec![matcher], &store);
    second.feed("all good\n", &mut store);
    second.finish(&mut store);
    assert_eq!(store.counts(), (0, 0));
}

#[test]
fn the_log_keeps_the_last_lines_without_colours() {
    let mut log = OutputLog::new(2);
    log.push("one\r\ntwo\n\u{1b}[31mthree\u{1b}[0m\nfour");
    assert_eq!(log.lines(), ["two", "three", "four"]);
    log.push_line("!");
    assert_eq!(log.lines(), ["three", "four!"]);
}

#[cfg(not(windows))]
#[test]
fn a_command_runs_and_its_output_comes_back() {
    let spec = CommandSpec { program: "sh".into(), args: vec!["-c".into(), "echo out; echo err 1>&2; exit 3".into()], cwd: std::env::temp_dir(), env: Vec::new(), display: String::new() };
    let (mut running, events) = RunningTask::start(&spec).unwrap();
    let mut output = String::new();
    for event in events.iter() {
        match event {
            RunEvent::Output(text) => output.push_str(&text),
            RunEvent::OutputClosed => break,
        }
    }
    assert!(output.contains("out\n") && output.contains("err\n"));
    assert_eq!(running.wait(), Some(3));
}


