//! Write, edit and shell ask Mirai with `session/request_permission` first, like every ACP agent.
//! Mirai judges the thread's access level and answers at once, or asks you.

use std::path::Path;
use std::rc::Rc;

use serde_json::{Value, json};

use super::server::Server;
use super::updates::tool_call;
use crate::session::state::Session;
use crate::tools::approval::{Approval, Approver};
use crate::turn::ChatBackend;

impl<B: ChatBackend + 'static> Server<B> {
    pub(super) fn approver(self: &Rc<Self>, session: &Session) -> Approver {
        let server = self.clone();
        let session_id = session.id.clone();
        let cwd = session.cwd.clone();
        let cancel = session.cancel.subscribe();
        Approver::new(move |call_id, tool_name, args| {
            let reply = server.request("session/request_permission", permission_params(&session_id, call_id, tool_name, args, &cwd));
            let mut cancel = cancel.clone();
            Box::pin(async move {
                tokio::select! {
                    reply = reply => reply.map(|message| approval_from_reply(&message)).unwrap_or(Approval::Cancelled),
                    _ = cancel.wait_for(|cancelled| *cancelled) => Approval::Cancelled,
                }
            })
        })
    }
}

/// The request's params: the tool call as its `tool_call` update showed it (kind, title, the whole
/// command in rawInput, the file in locations) and the usual options. "Always" is never remembered
/// here: Mirai is asked every time, so a lower access level applies at once.
pub(super) fn permission_params(session_id: &str, call_id: &str, tool_name: &str, args: &Value, cwd: &Path) -> Value {
    let mut call = tool_call(call_id, tool_name, args, cwd);
    if let Some(fields) = call.as_object_mut() {
        fields.remove("sessionUpdate");
        fields.remove("status");
    }
    let option = |id: &str, name: &str| json!({ "optionId": id, "kind": id, "name": name });
    json!({
        "sessionId": session_id,
        "toolCall": call,
        "options": [option("allow_once", "Allow"), option("allow_always", "Always allow"), option("reject_once", "Deny")],
    })
}

/// A picked "allow…" option allows; any other pick or an error refuses; "cancelled" did not answer.
pub(super) fn approval_from_reply(message: &Value) -> Approval {
    if message.get("error").is_some() {
        return Approval::Refused;
    }
    let outcome = message.pointer("/result/outcome");
    match outcome.and_then(|outcome| outcome.get("outcome")).and_then(Value::as_str) {
        Some("selected") => {
            let option_id = outcome.and_then(|outcome| outcome.get("optionId")).and_then(Value::as_str).unwrap_or_default();
            if option_id.starts_with("allow") { Approval::Allowed } else { Approval::Refused }
        }
        Some("cancelled") => Approval::Cancelled,
        _ => Approval::Refused,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picked(option_id: &str) -> Value {
        json!({ "id": 1, "result": { "outcome": { "outcome": "selected", "optionId": option_id } } })
    }

    #[::core::prelude::v1::test]
    fn allow_options_allow_and_the_rest_refuse() {
        assert_eq!(approval_from_reply(&picked("allow_once")), Approval::Allowed);
        assert_eq!(approval_from_reply(&picked("allow_always")), Approval::Allowed);
        assert_eq!(approval_from_reply(&picked("reject_once")), Approval::Refused);
        assert_eq!(approval_from_reply(&json!({ "id": 1, "error": { "message": "no" } })), Approval::Refused);
        assert_eq!(approval_from_reply(&json!({ "id": 1, "result": {} })), Approval::Refused);
        let cancelled = json!({ "id": 1, "result": { "outcome": { "outcome": "cancelled" } } });
        assert_eq!(approval_from_reply(&cancelled), Approval::Cancelled);
    }

    #[::core::prelude::v1::test]
    fn params_carry_the_whole_command_and_the_file() {
        let command = "git status && del /q build";
        let shell = permission_params("s1", "c1", "shell", &json!({ "command": command }), Path::new("C:/work"));
        assert_eq!(shell["sessionId"], "s1");
        assert_eq!(shell["toolCall"]["toolCallId"], "c1");
        assert_eq!(shell["toolCall"]["kind"], "execute");
        assert_eq!(shell["toolCall"]["rawInput"]["command"], command);
        assert!(shell["toolCall"].get("sessionUpdate").is_none());
        let kinds: Vec<&str> = shell["options"].as_array().unwrap().iter().map(|option| option["kind"].as_str().unwrap()).collect();
        assert_eq!(kinds, ["allow_once", "allow_always", "reject_once"]);
        let edit = permission_params("s1", "c2", "edit", &json!({ "path": "src/a.rs" }), Path::new("C:/work"));
        assert_eq!(edit["toolCall"]["kind"], "edit");
        assert!(edit["toolCall"]["locations"][0]["path"].as_str().unwrap().ends_with("a.rs"));
    }
}
