// Mirai's crate root; the modules below are ported from rscode (see their headers) except `run`, which is Mirai's.
//! VS Code tasks without GPUI: tasks.json, the built-in problem matchers and the collector that turns a task's
//! output into problems for the Problems panel.

pub mod configuration;
pub mod definitions;
pub mod problem_collector;
pub mod problem_matcher;
pub mod run;
pub mod templates;

/// How bad a parser message or a problem is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Info,
    Warning,
    Error,
}

/// JavaScript truthiness of a JSON value, as `if (value)` reads it.
pub(crate) fn truthy(value: Option<&serde_json::Value>) -> bool {
    use serde_json::Value;
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(value)) => *value,
        Some(Value::Number(number)) => number.as_f64().is_some_and(|number| number != 0.0 && !number.is_nan()),
        Some(Value::String(text)) => !text.is_empty(),
        Some(Value::Array(_) | Value::Object(_)) => true,
    }
}
