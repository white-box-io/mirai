//! PHPUnit `--log-junit` XML parser.

use std::path::Path;

use crate::discovery::php::test_id;
use crate::discovery::relative_path;
use crate::model::{TestFailure, TestLocation, TestOutcome, TestState};
use crate::xml;

struct CaseState {
    file: String,
    class: String,
    name: String,
    line: Option<u32>,
    failed: bool,
    skipped: bool,
    message_attr: String,
    body_tag: Option<(String, usize, String)>,
    body: String,
    failure_attr: String,
    duration_ms: Option<u64>,
}

pub(crate) fn parse_junit(root: &Path, xml_text: &str) -> Vec<TestOutcome> {
    let mut outcomes = Vec::new();
    let mut suite_name = String::new();
    let mut current: Option<CaseState> = None;
    let mut pos = 0;
    while let Some(tag) = xml::next_tag(xml_text, pos) {
        pos = tag.end;
        match tag.name.as_str() {
            "testsuite" => {
                if tag.closing {
                    suite_name.clear();
                } else if let Some(name) = tag.attr("name") {
                    suite_name = name.to_string();
                }
            }
            "testcase" => {
                if tag.closing {
                    if let Some(state) = current.take() {
                        if let Some(outcome) = finish_case(root, state) {
                            outcomes.push(outcome);
                        }
                    }
                    continue;
                }
                if let Some(state) = current.take() {
                    if let Some(outcome) = finish_case(root, state) {
                        outcomes.push(outcome);
                    }
                }
                let class = tag
                    .attr("class")
                    .or_else(|| tag.attr("classname"))
                    .filter(|value| !value.is_empty())
                    .unwrap_or(suite_name.as_str())
                    .to_string();
                let state = CaseState {
                    file: tag.attr("file").unwrap_or("").to_string(),
                    class,
                    name: tag.attr("name").unwrap_or("").to_string(),
                    line: tag.attr("line").and_then(|value| value.parse::<u32>().ok()),
                    failed: false,
                    skipped: false,
                    message_attr: String::new(),
                    body_tag: None,
                    body: String::new(),
                    failure_attr: String::new(),
                    duration_ms: tag.attr("time").and_then(parse_seconds_ms),
                };
                if tag.self_closing {
                    if let Some(outcome) = finish_case(root, state) {
                        outcomes.push(outcome);
                    }
                } else {
                    current = Some(state);
                }
            }
            "failure" | "error" | "skipped" if !tag.closing => {
                let Some(state) = current.as_mut() else { continue };
                if tag.name == "skipped" {
                    state.skipped = true;
                    continue;
                }
                state.failed = true;
                state.failure_attr = tag.attr("message").unwrap_or("").to_string();
                if !tag.self_closing {
                    state.body_tag = Some((tag.name.clone(), tag.end, tag.attr("message").unwrap_or("").to_string()));
                }
            }
            "failure" | "error" if tag.closing => {
                let Some(state) = current.as_mut() else { continue };
                if let Some((tag_name, content_start, _)) = state.body_tag.take() {
                    if tag_name == tag.name {
                        state.body = xml::decode_entities(xml_text[content_start..tag.start].trim());
                    }
                }
            }
            _ => {}
        }
    }
    if let Some(state) = current.take() {
        if let Some(outcome) = finish_case(root, state) {
            outcomes.push(outcome);
        }
    }
    outcomes
}

fn finish_case(root: &Path, state: CaseState) -> Option<TestOutcome> {
    if state.name.is_empty() {
        return None;
    }
    let class = if state.class.is_empty() {
        "Tests".to_string()
    } else {
        state.class.clone()
    };
    let rel_file = relative_path(root, &state.file);
    let id = test_id(&rel_file, &class, &state.name);
    let state_kind = if state.failed {
        TestState::Failed
    } else if state.skipped {
        TestState::Skipped
    } else {
        TestState::Passed
    };
    let mut failure = None;
    if state.failed {
        let body = state.body.trim().to_string();
        let attr = if state.failure_attr.is_empty() {
            state.message_attr.trim()
        } else {
            state.failure_attr.trim()
        };
        let message = if body.is_empty() {
            if attr.is_empty() { "test failed".to_string() } else { attr.to_string() }
        } else if attr.is_empty() || body.contains(attr) {
            body.clone()
        } else {
            format!("{attr}\n{body}")
        };
        let location = find_stack_location(root, &body).or_else(|| {
            if state.file.is_empty() {
                None
            } else {
                Some(TestLocation {
                    file: rel_file.clone(),
                    line: state.line.unwrap_or(0),
                })
            }
        });
        failure = Some(TestFailure { message, location });
    }
    Some(TestOutcome {
        id,
        state: state_kind,
        duration_ms: state.duration_ms,
        output: state.body,
        failure,
    })
}

fn parse_seconds_ms(text: &str) -> Option<u64> {
    let value: f64 = text.trim().parse().ok()?;
    Some((value * 1000.0).round() as u64)
}

fn find_stack_location(root: &Path, body: &str) -> Option<TestLocation> {
    for line in body.lines() {
        for token in line.split_whitespace() {
            let cleaned = token.trim_matches(|ch: char| matches!(ch, '(' | ')' | ',' | ';' | '"' | '\''));
            let Some((file, line_text)) = cleaned.rsplit_once(':') else { continue };
            let Ok(line_number) = line_text.parse::<u32>() else { continue };
            if !(file.contains('/') || file.contains('\\')) || !file.contains('.') {
                continue;
            }
            return Some(TestLocation {
                file: relative_path(root, file),
                line: line_number,
            });
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<testsuites>
  <testsuite name="Tests\MathTest" tests="3">
    <testcase name="testAdd" file="/proj/tests/MathTest.php" line="12" class="Tests\MathTest" time="0.005"/>
    <testcase name="testFail" file="/proj/tests/MathTest.php" line="20" class="Tests\MathTest" time="0.010">
      <failure type="PHPUnit\Framework\ExpectationFailedException">Failed asserting that 2 is identical to 3.
/proj/tests/MathTest.php:22</failure>
    </testcase>
    <testcase name="testSkip" file="/proj/tests/MathTest.php" line="30" class="Tests\MathTest">
      <skipped/>
    </testcase>
  </testsuite>
</testsuites>"#;

    #[test]
    fn parses_pass_fail_and_skip() {
        let outcomes = parse_junit(Path::new("/proj"), FIXTURE);
        assert_eq!(outcomes.len(), 3);
        assert_eq!(outcomes[0].id, "php:tests/MathTest.php::Tests\\MathTest::testAdd");
        assert_eq!(outcomes[0].state, TestState::Passed);
        assert_eq!(outcomes[0].duration_ms, Some(5));
        assert_eq!(outcomes[1].state, TestState::Failed);
        let failure = outcomes[1].failure.as_ref().unwrap();
        assert!(failure.message.contains("Failed asserting"));
        assert_eq!(
            failure.location,
            Some(TestLocation { file: "tests/MathTest.php".into(), line: 22 })
        );
        assert_eq!(outcomes[2].state, TestState::Skipped);
    }
}
