//! roadmap_propose: the agent hands its plan to Mirai, which shows it for approval.

use super::*;
use agent::thread::{RoadmapStep, StepRunsIn};

pub(super) fn schema() -> Value {
    let step = json!({
        "type": "object",
        "required": ["text"],
        "properties": {
            "text": text_property("What this step does, with the context a worker needs"),
            "runs_in": { "type": "string", "enum": ["here", "sub-thread"], "description": "here: you do it. sub-thread: another worker does it alone (big or parallel steps)." }
        }
    });
    tool(
        "roadmap_propose",
        "Plan first mode only: hand over your roadmap after researching read-only. Steps run in order. Mirai shows it to the user; end your turn right after this call and wait for approval.",
        &["steps"],
        json!({ "steps": { "type": "array", "items": step } }),
    )
}

fn text_property(description: &str) -> Value {
    json!({ "type": "string", "description": description })
}

pub(super) fn steps_from(arguments: &Value) -> Vec<RoadmapStep> {
    let entries = arguments.get("steps").and_then(Value::as_array).cloned().unwrap_or_default();
    entries
        .iter()
        .filter_map(|entry| {
            let text = entry.get("text").and_then(Value::as_str)?.trim().to_string();
            let runs_in = StepRunsIn::from_label(entry.get("runs_in").and_then(Value::as_str).unwrap_or("here"));
            Some(RoadmapStep::new(text, runs_in)).filter(|step| !step.text.is_empty())
        })
        .collect()
}

pub(super) async fn propose(hub: &HubHandle, arguments: &Value, caller_thread: Option<&str>) -> Result<Value> {
    let Some(thread_id) = caller_thread else { return Ok(json!({ "error": "roadmap_propose works only from a Mirai thread" })) };
    let steps = steps_from(arguments);
    if steps.is_empty() {
        return Ok(json!({ "error": "steps is required: a list of { text, runs_in } with at least one text" }));
    }
    hub.call(HubCall::RoadmapPropose { thread_id: thread_id.to_string(), steps }).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_keep_order_and_default_to_here() {
        let arguments = json!({ "steps": [
            { "text": "Add the table" },
            { "text": " Write tests ", "runs_in": "sub-thread" },
            { "text": "   " },
            { "runs_in": "here" }
        ] });
        let steps = steps_from(&arguments);
        assert_eq!(steps.len(), 2);
        assert_eq!((steps[0].text.as_str(), steps[0].runs_in), ("Add the table", StepRunsIn::Here));
        assert_eq!((steps[1].text.as_str(), steps[1].runs_in), ("Write tests", StepRunsIn::SubThread));
    }

    #[test]
    fn no_steps_gives_an_empty_list() {
        assert!(steps_from(&json!({})).is_empty());
    }

    #[test]
    fn the_schema_names_the_tool_and_requires_steps() {
        let schema = schema();
        assert_eq!(schema["name"], "roadmap_propose");
        assert_eq!(schema["inputSchema"]["required"][0], "steps");
    }
}
