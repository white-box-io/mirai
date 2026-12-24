//! Answering an agent's permission requests: at once when the session's access decides, else by you.

use super::*;
use crate::access::{self, AccessLevel, AccessRequest, SessionAccess, Verdict};

/// How a decision is written back to the agent that asked.
#[derive(Clone, Copy)]
enum ReplyStyle {
    Acp,
    /// `item/…/requestApproval`.
    CodexItem,
    /// The older `applyPatchApproval` / `execCommandApproval`.
    CodexLegacy,
}

impl ReplyStyle {
    /// The reply to your answer. Codex prompts offer "allow_once" and "reject_once".
    fn user_result(self, answer: Option<PermissionAnswer>) -> Value {
        match (self, answer) {
            (Self::Acp, Some(PermissionAnswer::Selected(option_id))) => selected(&option_id),
            (Self::Acp, _) => cancelled(),
            (_, Some(PermissionAnswer::Selected(option_id))) => self.codex_decision(option_id.starts_with("allow"), false),
            (_, _) => self.codex_decision(false, false),
        }
    }

    fn codex_decision(self, allowed: bool, for_session: bool) -> Value {
        let decision = match (self, allowed, for_session) {
            (Self::CodexLegacy, true, true) => "approved_for_session",
            (Self::CodexLegacy, true, false) => "approved",
            (Self::CodexLegacy, false, _) => "denied",
            (_, true, true) => "acceptForSession",
            (_, true, false) => "accept",
            (_, false, _) => "decline",
        };
        json!({ "decision": decision })
    }

    /// The reply when the access level decides without you. Below full access the agent is allowed only
    /// once, so it keeps asking Mirai.
    fn verdict_result(self, allowed: bool, access: &SessionAccess, options: &[PermissionOption]) -> Value {
        let full = access.level == AccessLevel::Full;
        match self {
            Self::Acp if allowed => {
                let option_id = allow_option_id(options, full).or_else(|| options.first().map(|option| option.option_id.clone()));
                selected(option_id.as_deref().unwrap_or("allow"))
            }
            Self::Acp => reject_option_id(options).map(|option_id| selected(&option_id)).unwrap_or_else(cancelled),
            _ => self.codex_decision(allowed, full),
        }
    }
}

fn selected(option_id: &str) -> Value {
    json!({ "outcome": { "outcome": "selected", "optionId": option_id } })
}

fn cancelled() -> Value {
    json!({ "outcome": { "outcome": "cancelled" } })
}

fn codex_options() -> Vec<PermissionOption> {
    let option = |id: &str, name: &str| PermissionOption { option_id: id.into(), kind: Some(id.into()), name: Some(name.into()) };
    vec![option("allow_once", "Allow once"), option("reject_once", "Deny")]
}

fn describe(request: &mut PermissionRequest, asked: &AccessRequest) {
    request.command = asked.command.clone();
    request.always_rule = asked.command.as_deref().and_then(access::suggested_rule);
    request.paths = asked.paths.clone();
}

impl Reader {
    pub(super) async fn answer_acp_permission(&self, params: &Value, id: Value) {
        let session_id = params.get("sessionId").and_then(Value::as_str).unwrap_or_default().to_string();
        let tool_call = self.tool_memory.complete(&session_id, params.get("toolCall").unwrap_or(&Value::Null));
        let asked = access_requests::acp_access_request(&tool_call);
        let mut params = params.clone();
        params["toolCall"] = tool_call;
        let mut request = parse_permission_request(&params, numeric_request_id(&id));
        describe(&mut request, &asked);
        self.decide(session_id, request, asked, ReplyStyle::Acp, id).await;
    }

    /// False when `method` is not a Codex approval.
    pub(super) async fn answer_codex_approval(&self, method: &str, params: &Value, id: Value) -> bool {
        let session_id = params.get("threadId").or_else(|| params.get("conversationId")).and_then(Value::as_str).unwrap_or_default().to_string();
        let item_id = access_requests::codex_item_id(params).map(String::from);
        let tool_call = self.tool_memory.complete(&session_id, &json!({ "toolCallId": item_id }));
        let Some(asked) = access_requests::codex_access_request(method, params, &tool_call) else { return false };
        let is_command = asked.kind == access::RequestKind::Command;
        let title = match &asked.command {
            Some(command) => command.clone(),
            None if !asked.paths.is_empty() => asked.paths.join(", "),
            None => if is_command { "command".to_string() } else { "file changes".to_string() },
        };
        let mut request = PermissionRequest {
            request_id: numeric_request_id(&id),
            tool_call_id: item_id,
            tool_kind: Some(if is_command { "execute" } else { "edit" }.to_string()),
            title,
            description: params.get("reason").and_then(Value::as_str).map(String::from),
            options: codex_options(),
            command: None,
            always_rule: None,
            paths: Vec::new(),
        };
        describe(&mut request, &asked);
        let style = if method.starts_with("item/") { ReplyStyle::CodexItem } else { ReplyStyle::CodexLegacy };
        self.decide(session_id, request, asked, style, id).await;
        true
    }

    async fn decide(&self, session_id: String, request: PermissionRequest, asked: AccessRequest, style: ReplyStyle, id: Value) {
        let access = access::session_access(&session_id);
        let allowed = match access::judge(&access, &asked) {
            Verdict::Allow => true,
            Verdict::Deny => false,
            Verdict::AskUser => return self.ask_you(session_id, request, style, id).await,
        };
        let reply = json!({ "jsonrpc": "2.0", "id": id, "result": style.verdict_result(allowed, &access, &request.options) });
        let _ = write_line(&self.stdin, &reply).await;
    }

    async fn ask_you(&self, session_id: String, request: PermissionRequest, style: ReplyStyle, id: Value) {
        let request_id = request.request_id;
        let _ = self.events.send(AgentEvent::Log(format!("mirai: session {session_id} waits for your approval (permission request {id})")));
        let (answer_sender, answer_receiver) = oneshot::channel();
        self.permission_answers.lock().await.insert((session_id.clone(), request_id), answer_sender);
        let _ = self.events.send(AgentEvent::PermissionRequest { session_id: session_id.clone(), request });
        // Wait for the UI's answer on its own task: the reader must keep reading updates meanwhile.
        let stdin = self.stdin.clone();
        let answers = self.permission_answers.clone();
        let key = (session_id, request_id);
        tokio::spawn(async move {
            let answer = tokio::time::timeout(PERMISSION_ANSWER_TIMEOUT, answer_receiver).await.ok().and_then(Result::ok);
            answers.lock().await.remove(&key);
            let reply = json!({ "jsonrpc": "2.0", "id": id, "result": style.user_result(answer) });
            let _ = write_line(&stdin, &reply).await;
        });
    }
}
