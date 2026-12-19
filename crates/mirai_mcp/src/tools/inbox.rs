//! Messages that arrived while an agent worked ride along on its next tool result.

use super::*;

/// The tool result text, with the waiting inbox block added after it when there is one.
pub(super) fn with_inbox_block(result_text: String, inbox_block: Option<&str>) -> String {
    match inbox_block.filter(|block| !block.is_empty()) {
        Some(block) => format!("{result_text}\n\n{block}"),
        None => result_text,
    }
}

/// Takes what waits for `caller_thread` (None for a call without a thread) and appends it to the result.
pub(super) async fn append_inbox(hub: &HubHandle, caller_thread: Option<&str>, result_text: String) -> String {
    let Some(thread_id) = caller_thread else { return result_text };
    let taken = hub.call(HubCall::TakeInbox { thread_id: thread_id.to_string() }).await.unwrap_or_default();
    with_inbox_block(result_text, taken.get("text").and_then(Value::as_str))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inbox_block_is_appended_after_the_result() {
        let text = with_inbox_block("{\"ok\":true}".into(), Some("[Team room, new while you worked]\n- API: hi\nRead them now and adjust your work."));
        assert_eq!(text, "{\"ok\":true}\n\n[Team room, new while you worked]\n- API: hi\nRead them now and adjust your work.");
    }

    #[test]
    fn an_empty_inbox_leaves_the_result_alone() {
        assert_eq!(with_inbox_block("result".into(), None), "result");
        assert_eq!(with_inbox_block("result".into(), Some("")), "result");
    }
}
