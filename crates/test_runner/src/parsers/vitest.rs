//! Vitest `--reporter=json` output parser.

use std::path::Path;

use serde_json::Value;

use crate::discovery::js::test_id;
use crate::discovery::relative_path;
use crate::model::{TestFailure, TestLocation, TestOutcome, TestState};

pub(crate) fn parse(root: &Path, json_text: &str) -> Vec<TestOutcome> {
    let Some(value) = parse_json(json_text) else { return Vec::new() };
    let Some(results) = value.get("testResults").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut outcomes = Vec::new();
    for file_result in results {
        let raw_name = file_result.get("name").and_then(Value::as_str).unwrap_or("");
        let rel_file = relative_path(root, raw_name);
        let Some(assertions) = file_result.get("assertionResults").and_then(Value::as_array) else {
            continue;
        };
        for assertion in assertions {
            let title = assertion.get("title").and_then(Value::as_str).unwrap_or("");
            if title.is_empty() {
                continue;
            }
            let ancestors: Vec<String> = assertion
                .get("ancestorTitles")
                .and_then(Value::as_array)
                .map(|items| {
                    items
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            let id = test_id(&rel_file, &ancestors, title);
            let raw_status = assertion.get("status").and_then(Value::as_str).unwrap_or("");
            let state = match raw_status {
                "passed" => TestState::Passed,
                "failed" => TestState::Failed,
                "pending" | "skipped" | "todo" | "disabled" => TestState::Skipped,
                _ => TestState::NotRun,
            };
            let duration_ms = assertion
                .get("duration")
                .and_then(Value::as_f64)
                .map(|ms| ms.max(0.0).round() as u64);
            let messages: Vec<String> = assertion
                .get("failureMessages")
                .and_then(Value::as_array)
                .map(|items| {
                    items
                        .iter()
                        .filter_map(Value::as_str)
                        .filter(|text| !text.trim().is_empty())
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            let mut output = String::new();
            let mut failure = None;
            if state == TestState::Failed {
                output = messages.join("\n\n");
                let location = location_from_messages(root, &messages).or_else(|| {
                    assertion
                        .get("location")
                        .and_then(|loc| loc.get("line"))
                        .and_then(Value::as_u64)
                        .filter(|line| *line > 0)
                        .map(|line| TestLocation {
                            file: rel_file.clone(),
                            line: line as u32,
                        })
                });
                failure = Some(TestFailure {
                    message: if output.is_empty() { "test failed".to_string() } else { output.clone() },
                    location,
                });
            }
            outcomes.push(TestOutcome {
                id,
                state,
                duration_ms,
                output,
                failure,
            });
        }
    }
    outcomes
}

fn parse_json(text: &str) -> Option<Value> {
    if let Ok(value) = serde_json::from_str::<Value>(text) {
        return Some(value);
    }
    let start = text.find('{')?;
    let end = text.rfind('}')?;
    if end <= start {
        return None;
    }
    serde_json::from_str(&text[start..=end]).ok()
}

fn location_from_messages(root: &Path, messages: &[String]) -> Option<TestLocation> {
    for message in messages {
        for line in message.lines() {
            for token in line.split_whitespace() {
                let cleaned = token.trim_matches(|ch: char| matches!(ch, '(' | ')' | ',' | '\'' | '"'));
                if let Some(location) = parse_stack_token(root, cleaned) {
                    return Some(location);
                }
            }
        }
    }
    None
}

fn parse_stack_token(root: &Path, token: &str) -> Option<TestLocation> {
    let mut parts = token.rsplitn(3, ':');
    let column = parts.next()?;
    let line = parts.next()?;
    let file = parts.next()?;
    column.parse::<u32>().ok()?;
    let line_number: u32 = line.parse().ok()?;
    if !(file.contains('/') || file.contains('\\') || file.contains('.')) {
        return None;
    }
    Some(TestLocation {
        file: relative_path(root, file),
        line: line_number,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = r#"{
      "numTotalTests": 3,
      "testResults": [
        {
          "name": "/proj/src/math.test.js",
          "status": "failed",
          "assertionResults": [
            {
              "ancestorTitles": ["math"],
              "title": "adds",
              "status": "passed",
              "duration": 1.4,
              "failureMessages": []
            },
            {
              "ancestorTitles": ["math"],
              "title": "fails",
              "status": "failed",
              "duration": 2.6,
              "failureMessages": ["AssertionError: expected 1 to be 2\n    at /proj/src/math.test.js:7:5"]
            },
            {
              "ancestorTitles": [],
              "title": "todo",
              "status": "pending",
              "failureMessages": []
            }
          ]
        }
      ]
    }"#;

    #[test]
    fn parses_vitest_json_fixture() {
        let outcomes = parse(Path::new("/proj"), FIXTURE);
        assert_eq!(outcomes.len(), 3);
        assert_eq!(outcomes[0].id, "js:src/math.test.js::math::adds");
        assert_eq!(outcomes[0].state, TestState::Passed);
        assert_eq!(outcomes[0].duration_ms, Some(1));
        assert_eq!(outcomes[1].state, TestState::Failed);
        let failure = outcomes[1].failure.as_ref().unwrap();
        assert!(failure.message.contains("expected 1 to be 2"));
        assert_eq!(
            failure.location,
            Some(TestLocation { file: "src/math.test.js".into(), line: 7 })
        );
        assert_eq!(outcomes[2].state, TestState::Skipped);
        assert_eq!(outcomes[2].id, "js:src/math.test.js::::todo");
    }

    #[test]
    fn tolerates_noise_around_json() {
        let noisy = format!("some log\n{FIXTURE}\n");
        assert_eq!(parse(Path::new("/proj"), &noisy).len(), 3);
    }
}
