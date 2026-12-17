//! While a thread researches or waits for approval, tools that change things are refused.

use super::*;
use agent::acp::{PermissionAnswer, PermissionOption, PermissionRequest};

const CHANGING_KINDS: &[&str] = &["edit", "write", "delete", "move", "execute"];

/// Read, search, fetch, think and every other kind (MCP tools such as roadmap_propose) are always allowed.
pub fn may_run_tool(phase: PlanPhase, kind: &str) -> bool {
    !phase.is_read_only() || !CHANGING_KINDS.contains(&kind.to_lowercase().as_str())
}

fn blocked_note(title: &str, phase: PlanPhase) -> String {
    let why = if phase == PlanPhase::Proposed { "the roadmap waits for your approval" } else { "plan first is still researching" };
    format!("plan first: blocked \"{title}\" because {why}. Nothing changes until you approve the roadmap.")
}

pub(super) fn reject_option_id(options: &[PermissionOption]) -> Option<String> {
    let by_kind = |kind: &str| options.iter().find(|option| option.kind.as_deref() == Some(kind)).map(|option| option.option_id.clone());
    by_kind("reject_once").or_else(|| by_kind("reject_always"))
}

pub(super) fn tool_kind_of_request(thread: &Thread, request: &PermissionRequest) -> Option<String> {
    request.tool_kind.clone().or_else(|| {
        let tool_call_id = request.tool_call_id.as_deref()?;
        thread.items.iter().rev().find_map(|item| match item {
            ChatItem::Tool { id, kind, .. } if id == tool_call_id && !kind.is_empty() => Some(kind.clone()),
            _ => None,
        })
    })
}

impl Hub {
    /// Answers a permission request with a rejection when plan mode forbids the tool. True when it did.
    pub(crate) fn reject_if_plan_blocks(&mut self, thread_index: usize, session_id: &str, request: &PermissionRequest) -> bool {
        let thread = &mut self.threads[thread_index];
        let phase = thread.plan_phase();
        let kind = tool_kind_of_request(thread, request).unwrap_or_default();
        if may_run_tool(phase, &kind) {
            return false;
        }
        thread.items.push(ChatItem::Note(blocked_note(&request.title, phase)));
        let answer = match reject_option_id(&request.options) {
            Some(option_id) => PermissionAnswer::Selected(option_id),
            None => PermissionAnswer::Cancelled,
        };
        let (agent_index, request_id, session_id) = (thread.agent_index, request.request_id, session_id.to_string());
        let pool = self.pool.clone();
        tokio::spawn(async move {
            if let Ok(connection) = pool.wake(agent_index).await {
                connection.answer_permission(&session_id, request_id, answer).await;
            }
        });
        true
    }
}
