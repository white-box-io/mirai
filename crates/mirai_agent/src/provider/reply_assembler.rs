use std::collections::BTreeMap;

use serde_json::Value;

use super::error::{ProviderError, error_from_stream_payload};
use super::types::{StreamEvent, ToolCall};

#[derive(Default)]
struct PartialCall {
    id: String,
    name: String,
    arguments: String,
}

#[derive(Default)]
pub struct ReplyAssembler {
    partial_calls: BTreeMap<usize, PartialCall>,
    finish_reason: Option<String>,
    finished: bool,
}

impl ReplyAssembler {
    pub fn handle_payload(&mut self, payload: &str, on_event: &mut impl FnMut(StreamEvent)) -> Result<(), ProviderError> {
        let Ok(chunk) = serde_json::from_str::<Value>(payload) else {
            return Ok(());
        };
        if chunk.get("error").is_some_and(|error| !error.is_null()) {
            return Err(error_from_stream_payload(&chunk["error"]));
        }
        if let Some(choice) = chunk["choices"].get(0) {
            self.handle_choice(choice, on_event);
        }
        if let Some(usage) = chunk.get("usage").filter(|usage| usage.is_object()) {
            on_event(usage_event(usage));
        }
        Ok(())
    }

    pub fn finish(&mut self, on_event: &mut impl FnMut(StreamEvent)) {
        if self.finished {
            return;
        }
        self.finished = true;
        self.flush_tool_calls(on_event);
        let reason = self.finish_reason.take().unwrap_or_else(|| "unknown".to_string());
        on_event(StreamEvent::Finished { reason });
    }

    fn handle_choice(&mut self, choice: &Value, on_event: &mut impl FnMut(StreamEvent)) {
        let delta = &choice["delta"];
        let reasoning = delta["reasoning_content"].as_str().or_else(|| delta["reasoning"].as_str());
        if let Some(text) = reasoning.filter(|text| !text.is_empty()) {
            on_event(StreamEvent::ReasoningDelta(text.to_string()));
        }
        if let Some(text) = delta["content"].as_str().filter(|text| !text.is_empty()) {
            on_event(StreamEvent::TextDelta(text.to_string()));
        }
        if let Some(call_deltas) = delta["tool_calls"].as_array() {
            call_deltas.iter().for_each(|call_delta| self.add_call_delta(call_delta));
        }
        if let Some(reason) = choice["finish_reason"].as_str() {
            self.finish_reason = Some(reason.to_string());
            self.flush_tool_calls(on_event);
        }
    }

    fn add_call_delta(&mut self, call_delta: &Value) {
        let index = call_delta["index"].as_u64().unwrap_or(0) as usize;
        let partial = self.partial_calls.entry(index).or_default();
        if let Some(id) = call_delta["id"].as_str() {
            partial.id = id.to_string();
        }
        if let Some(name) = call_delta["function"]["name"].as_str() {
            partial.name.push_str(name);
        }
        if let Some(arguments) = call_delta["function"]["arguments"].as_str() {
            partial.arguments.push_str(arguments);
        }
    }

    fn flush_tool_calls(&mut self, on_event: &mut impl FnMut(StreamEvent)) {
        for (index, partial) in std::mem::take(&mut self.partial_calls) {
            let id = if partial.id.is_empty() { format!("call_{index}") } else { partial.id };
            let arguments = if partial.arguments.is_empty() { "{}".to_string() } else { partial.arguments };
            on_event(StreamEvent::ToolCallDone(ToolCall { id, name: partial.name, arguments }));
        }
    }
}

fn usage_event(usage: &Value) -> StreamEvent {
    StreamEvent::Usage {
        input: usage["prompt_tokens"].as_u64().unwrap_or(0),
        output: usage["completion_tokens"].as_u64().unwrap_or(0),
        cached: usage["prompt_tokens_details"]["cached_tokens"].as_u64().unwrap_or(0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(payloads: &[&str]) -> Vec<StreamEvent> {
        let mut assembler = ReplyAssembler::default();
        let mut events = Vec::new();
        for payload in payloads {
            assembler.handle_payload(payload, &mut |event| events.push(event)).unwrap();
        }
        assembler.finish(&mut |event| events.push(event));
        events
    }

    #[::core::prelude::v1::test]
    fn joins_tool_call_argument_fragments() {
        let events = run(&[
            r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"id":"c1","function":{"name":"read","arguments":"{\"pa"}}]}}]}"#,
            r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"th\":"}}]}}]}"#,
            r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"\"a\"}"}}]},"finish_reason":"tool_calls"}]}"#,
        ]);
        let call = ToolCall { id: "c1".into(), name: "read".into(), arguments: "{\"path\":\"a\"}".into() };
        assert_eq!(events[0], StreamEvent::ToolCallDone(call));
        assert_eq!(events[1], StreamEvent::Finished { reason: "tool_calls".into() });
    }

    #[::core::prelude::v1::test]
    fn keeps_two_calls_apart_by_index() {
        let events = run(&[
            r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"id":"a","function":{"name":"x","arguments":"{}"}},{"index":1,"id":"b","function":{"name":"y","arguments":"{}"}}]},"finish_reason":"tool_calls"}]}"#,
        ]);
        assert!(matches!(&events[0], StreamEvent::ToolCallDone(call) if call.id == "a"));
        assert!(matches!(&events[1], StreamEvent::ToolCallDone(call) if call.id == "b"));
    }

    #[::core::prelude::v1::test]
    fn reads_usage_with_cached_tokens() {
        let events = run(&[
            r#"{"choices":[],"usage":{"prompt_tokens":10,"completion_tokens":5,"prompt_tokens_details":{"cached_tokens":4}}}"#,
        ]);
        assert_eq!(events[0], StreamEvent::Usage { input: 10, output: 5, cached: 4 });
    }

    #[::core::prelude::v1::test]
    fn reads_both_reasoning_field_names() {
        let events = run(&[
            r#"{"choices":[{"delta":{"reasoning_content":"think"}}]}"#,
            r#"{"choices":[{"delta":{"reasoning":"more"}}]}"#,
        ]);
        assert_eq!(events[0], StreamEvent::ReasoningDelta("think".into()));
        assert_eq!(events[1], StreamEvent::ReasoningDelta("more".into()));
    }

    #[::core::prelude::v1::test]
    fn error_chunk_becomes_typed_error() {
        let mut assembler = ReplyAssembler::default();
        let result = assembler.handle_payload(r#"{"error":{"code":429,"message":"slow"}}"#, &mut |_| {});
        assert_eq!(result, Err(ProviderError::RateLimited { retry_after_secs: None }));
    }
}
