//! Rust libtest output parser: test result lines, failure sections and panic locations.

use std::collections::{HashMap, HashSet};

use crate::discovery::rust::{RustTarget, TargetMap, test_id};
use crate::model::{TestEvent, TestFailure, TestLocation, TestOutcome, TestState};

struct ResultLine {
    name: String,
    state: TestState,
    duration_ms: Option<u64>,
}

fn parse_result_line(line: &str) -> Option<ResultLine> {
    let trimmed = line.trim_start();
    let rest = trimmed.strip_prefix("test ")?;
    let (left, right) = rest.split_once(" ... ")?;
    let mut name = left.trim();
    if let Some(stripped) = name.strip_suffix(" - should panic") {
        name = stripped.trim();
    }
    if name.is_empty() {
        return None;
    }
    let result = right.trim();
    let (state, tail) = if let Some(tail) = result.strip_prefix("ok") {
        if !tail.is_empty() && !tail.starts_with(' ') && !tail.starts_with('(') && !tail.starts_with('<') {
            return None;
        }
        (TestState::Passed, tail.trim())
    } else if let Some(tail) = result.strip_prefix("FAILED") {
        (TestState::Failed, tail.trim())
    } else if let Some(tail) = result.strip_prefix("ignored") {
        (TestState::Skipped, tail.trim())
    } else {
        return None;
    };
    Some(ResultLine {
        name: name.to_string(),
        state,
        duration_ms: parse_duration(tail),
    })
}

fn parse_duration(text: &str) -> Option<u64> {
    let cleaned = text.trim().trim_matches(|ch: char| matches!(ch, '(' | ')' | '<' | '>' | '[' | ']'));
    let seconds = cleaned.strip_suffix('s')?.trim();
    let value: f64 = seconds.parse().ok()?;
    Some((value * 1000.0).round() as u64)
}

fn parse_section_header(line: &str) -> Option<String> {
    let rest = line.trim_end().strip_prefix("---- ")?;
    let name = rest.strip_suffix(" stdout ----")?;
    Some(name.trim().to_string())
}

/// Parse the full combined (stdout + stderr in arrival order) libtest output for one cargo run.
pub(crate) fn parse(output: &str, targets: &TargetMap) -> Vec<TestOutcome> {
    let mut outcomes: Vec<TestOutcome> = Vec::new();
    let mut index_by_id: HashMap<String, usize> = HashMap::new();
    let mut sections: HashMap<String, String> = HashMap::new();
    let mut current_section: Option<(String, Vec<String>)> = None;
    let mut current_target: Option<RustTarget> = None;

    for line in output.lines() {
        if let Some(target) = targets.resolve_line(line) {
            current_target = Some(target);
            continue;
        }
        if let Some(header) = parse_section_header(line) {
            flush_section(&mut current_section, &mut sections);
            let section_id = current_target
                .as_ref()
                .map(|target| test_id(target, &header))
                .unwrap_or(header);
            current_section = Some((section_id, Vec::new()));
            continue;
        }
        if current_section.is_some() && (line.trim() == "failures:" || line.starts_with("test result:")) {
            flush_section(&mut current_section, &mut sections);
        }
        if let Some((_, body)) = current_section.as_mut() {
            body.push(line.to_string());
            continue;
        }
        if let Some(result) = parse_result_line(line) {
            let Some(target) = current_target.as_ref() else { continue };
            let id = test_id(target, &result.name);
            let outcome = TestOutcome {
                id: id.clone(),
                state: result.state,
                duration_ms: result.duration_ms,
                output: String::new(),
                failure: None,
            };
            if let Some(&index) = index_by_id.get(&id) {
                outcomes[index] = outcome;
            } else {
                index_by_id.insert(id, outcomes.len());
                outcomes.push(outcome);
            }
        }
    }
    flush_section(&mut current_section, &mut sections);

    for outcome in &mut outcomes {
        if outcome.state != TestState::Failed {
            continue;
        }
        if let Some(section) = sections.remove(&outcome.id) {
            let body = section.trim_end().to_string();
            outcome.failure = Some(failure_from_section(&body));
            outcome.output = body;
        } else {
            outcome.failure = Some(TestFailure {
                message: "test failed".to_string(),
                location: None,
            });
        }
    }
    outcomes
}

fn flush_section(current: &mut Option<(String, Vec<String>)>, sections: &mut HashMap<String, String>) {
    if let Some((name, lines)) = current.take() {
        sections.entry(name).or_insert_with(|| lines.join("\n"));
    }
}

fn failure_from_section(body: &str) -> TestFailure {
    let mut location = None;
    let mut message_lines = Vec::new();
    let mut after_panic = false;
    for line in body.lines() {
        let trimmed = line.trim();
        if !after_panic {
            if let Some(pos) = trimmed.find("panicked at ") {
                let after = trimmed[pos + "panicked at ".len()..].trim();
                location = parse_location_candidate(after);
                after_panic = true;
                continue;
            }
        } else {
            if trimmed.starts_with("note: run with") {
                break;
            }
            message_lines.push(line.to_string());
        }
    }
    let message = if after_panic {
        let joined = message_lines.join("\n").trim().to_string();
        if joined.is_empty() { fallback_message(body) } else { joined }
    } else {
        fallback_message(body)
    };
    TestFailure { message, location }
}

fn parse_location_candidate(after: &str) -> Option<TestLocation> {
    let first = after.split_whitespace().next().unwrap_or(after);
    parse_file_line_col(first).or_else(|| parse_file_line_col(after))
}

fn parse_file_line_col(raw: &str) -> Option<TestLocation> {
    let text = raw
        .trim()
        .trim_end_matches(|ch: char| ch == ':' || ch == ',' || ch == '\'' || ch == '"' || ch.is_whitespace());
    let (before_last, last) = text.rsplit_once(':')?;
    let last_number: u32 = last.trim().parse().ok()?;
    if let Some((file, line_text)) = before_last.rsplit_once(':') {
        if let Ok(line) = line_text.trim().parse::<u32>() {
            return Some(TestLocation {
                file: file.trim().to_string(),
                line,
            });
        }
    }
    Some(TestLocation {
        file: before_last.trim().to_string(),
        line: last_number,
    })
}

fn fallback_message(body: &str) -> String {
    let message = body
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with("note: run with"))
        .collect::<Vec<_>>()
        .join("\n");
    if message.is_empty() {
        "test failed".to_string()
    } else {
        message
    }
}

/// Emits started/finished events live for libtest lines; failed tests wait for the
/// failure sections at the end of the run. Expects combined stdout+stderr lines.
pub(crate) struct LiveParser {
    targets: TargetMap,
    current: Option<RustTarget>,
    started: HashSet<String>,
    finished: HashSet<String>,
}

impl LiveParser {
    pub(crate) fn new(targets: TargetMap) -> Self {
        Self {
            targets,
            current: None,
            started: HashSet::new(),
            finished: HashSet::new(),
        }
    }

    pub(crate) fn feed_line(&mut self, line: &str) -> Vec<TestEvent> {
        if let Some(target) = self.targets.resolve_line(line) {
            self.current = Some(target);
            return Vec::new();
        }
        let Some(result) = parse_result_line(line) else { return Vec::new() };
        let Some(target) = self.current.as_ref() else { return Vec::new() };
        let id = test_id(target, &result.name);
        let mut events = Vec::new();
        if self.started.insert(id.clone()) {
            events.push(TestEvent::TestStarted { id: id.clone() });
        }
        if result.state != TestState::Failed {
            self.finished.insert(id.clone());
            events.push(TestEvent::TestFinished(TestOutcome {
                id,
                state: result.state,
                duration_ms: result.duration_ms,
                output: String::new(),
                failure: None,
            }));
        }
        events
    }

    pub(crate) fn has_started(&self, id: &str) -> bool {
        self.started.contains(id)
    }

    pub(crate) fn is_finished(&self, id: &str) -> bool {
        self.finished.contains(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn demo_targets() -> TargetMap {
        let metadata = json!({
            "packages": [{
                "name": "demo",
                "manifest_path": "C:/ws/demo/Cargo.toml",
                "targets": [{"name": "demo", "kind": ["lib"], "src_path": "C:/ws/demo/src/lib.rs"}]
            }]
        });
        TargetMap::from_metadata(&metadata)
    }

    const FIXTURE: &str = r#"     Running unittests src\lib.rs (target\debug\deps\demo-0123456789abcdef.exe)
running 3 tests
test tests::passes ... ok
test tests::fails ... FAILED
test tests::skips ... ignored

failures:

---- tests::fails stdout ----
thread 'tests::fails' panicked at src/lib.rs:10:5:
assertion `left == right` failed
  left: 1
 right: 2
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

failures:
    tests::fails

test result: FAILED. 1 passed; 1 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.00s
"#;

    #[test]
    fn parses_passed_failed_and_ignored() {
        let outcomes = parse(FIXTURE, &demo_targets());
        assert_eq!(outcomes.len(), 3);
        assert_eq!(outcomes[0].id, "rust:demo:lib:demo:tests::passes");
        assert_eq!(outcomes[0].state, TestState::Passed);
        assert_eq!(outcomes[1].state, TestState::Failed);
        assert_eq!(outcomes[2].state, TestState::Skipped);
        let failure = outcomes[1].failure.as_ref().unwrap();
        assert_eq!(failure.location, Some(TestLocation { file: "src/lib.rs".into(), line: 10 }));
        assert!(failure.message.contains("assertion `left == right` failed"));
        assert!(outcomes[1].output.contains("left: 1"));
    }

    #[test]
    fn attributes_same_test_name_to_two_crates() {
        let metadata = json!({
            "packages": [
                {
                    "name": "a",
                    "manifest_path": "C:/ws/a/Cargo.toml",
                    "targets": [{"name": "a", "kind": ["lib"], "src_path": "C:/ws/a/src/lib.rs"}]
                },
                {
                    "name": "b",
                    "manifest_path": "C:/ws/b/Cargo.toml",
                    "targets": [{"name": "b", "kind": ["lib"], "src_path": "C:/ws/b/src/lib.rs"}]
                }
            ]
        });
        let targets = TargetMap::from_metadata(&metadata);
        let output = "     Running unittests src\\lib.rs (target\\debug\\deps\\a-1a2b3c4d5e6f7890.exe)\n\
test tests::same ... ok\n\
     Running unittests src\\lib.rs (target\\debug\\deps\\b-0f1e2d3c4b5a6978.exe)\n\
test tests::same ... FAILED\n\
\n\
failures:\n\
\n\
---- tests::same stdout ----\n\
thread 'tests::same' panicked at crates/b/src/lib.rs:4:9:\n\
boom in b\n\
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace\n";
        let outcomes = parse(output, &targets);
        assert_eq!(outcomes.len(), 2);
        assert_eq!(outcomes[0].id, "rust:a:lib:a:tests::same");
        assert_eq!(outcomes[0].state, TestState::Passed);
        assert_eq!(outcomes[1].id, "rust:b:lib:b:tests::same");
        assert_eq!(outcomes[1].state, TestState::Failed);
        assert!(outcomes[1].failure.as_ref().unwrap().message.contains("boom in b"));
    }

    #[test]
    fn live_parser_defers_failed_tests() {
        let mut live = LiveParser::new(demo_targets());
        assert!(live
            .feed_line("     Running unittests src\\lib.rs (target\\debug\\deps\\demo-0123456789abcdef.exe)")
            .is_empty());
        let events: Vec<_> = live.feed_line("test tests::passes ... ok").into_iter().collect();
        assert_eq!(events.len(), 2);
        assert!(matches!(events[0], TestEvent::TestStarted { .. }));
        assert!(matches!(events[1], TestEvent::TestFinished(_)));
        assert!(live.is_finished("rust:demo:lib:demo:tests::passes"));
        let failed = live.feed_line("test tests::fails ... FAILED");
        assert_eq!(failed.len(), 1);
        assert!(matches!(failed[0], TestEvent::TestStarted { .. }));
        assert!(!live.is_finished("rust:demo:lib:demo:tests::fails"));
    }

    #[test]
    fn parses_duration_and_windows_location() {
        let line = parse_result_line("test a::b ... ok (0.25s)").unwrap();
        assert_eq!(line.duration_ms, Some(250));
        let loc = parse_file_line_col("F:\\proj\\src\\lib.rs:12:3").unwrap();
        assert_eq!(loc, TestLocation { file: "F:\\proj\\src\\lib.rs".into(), line: 12 });
    }
}
