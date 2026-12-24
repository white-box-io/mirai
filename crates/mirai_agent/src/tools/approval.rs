//! Asking Mirai before a tool changes files or runs a command. Mirai answers from the thread's access
//! level (Read only, Ask, Edit, Full) or shows you the prompt, the same way it does for every other agent.

use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;

use serde_json::Value;

use super::context::{ToolContext, ToolOutput};
use super::read_only_gate::changes_things;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Approval {
    Allowed,
    Refused,
    /// Nobody answered, the turn was stopped or Mirai went away.
    Cancelled,
}

pub type ApprovalFuture = Pin<Box<dyn Future<Output = Approval>>>;

/// Asks about one tool call: (call id, tool name, arguments).
#[derive(Clone)]
pub struct Approver(Rc<dyn Fn(&str, &str, &Value) -> ApprovalFuture>);

impl Approver {
    pub fn new(ask: impl Fn(&str, &str, &Value) -> ApprovalFuture + 'static) -> Self {
        Self(Rc::new(ask))
    }
}

impl std::fmt::Debug for Approver {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Approver")
    }
}

/// None when the tool may run; else the answer to hand the model. Reads, MCP tools and plan-first
/// sessions (where the read-only gate refuses anyway) are never asked about.
pub async fn check(ctx: &ToolContext, call_id: &str, tool_name: &str, args: &Value) -> Option<ToolOutput> {
    let approver = ctx.approver.as_ref().filter(|_| !ctx.read_only && changes_things(tool_name))?;
    refusal_for((approver.0)(call_id, tool_name, args).await, tool_name)
}

pub fn refusal_for(approval: Approval, tool_name: &str) -> Option<ToolOutput> {
    let text = match approval {
        Approval::Allowed => return None,
        Approval::Refused => format!(
            "'{tool_name}' was refused: this thread's access level does not allow it, or the user said no. \
Do not try the same change another way. Say what you wanted to do and why, and let the user decide."
        ),
        Approval::Cancelled => format!("'{tool_name}' did not run: the user did not answer, or the turn was stopped."),
    };
    Some(ToolOutput::error(text))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::test_support::TestDir;
    use serde_json::json;
    use std::cell::RefCell;

    fn answering(approval: Approval, asked: Rc<RefCell<Vec<String>>>) -> Approver {
        Approver::new(move |_call_id, tool_name, _args| {
            asked.borrow_mut().push(tool_name.to_string());
            Box::pin(async move { approval })
        })
    }

    fn block_on<T>(future: impl Future<Output = T>) -> T {
        tokio::runtime::Builder::new_current_thread().build().unwrap().block_on(future)
    }

    #[test]
    fn only_changing_tools_are_asked_about() {
        let asked = Rc::new(RefCell::new(Vec::new()));
        let mut dir = TestDir::new();
        dir.ctx.approver = Some(answering(Approval::Refused, asked.clone()));
        for tool in ["read", "grep", "glob", "mcp__brain__search"] {
            assert!(block_on(check(&dir.ctx, "c", tool, &json!({}))).is_none(), "{tool}");
        }
        for tool in ["write", "edit", "shell"] {
            let refusal = block_on(check(&dir.ctx, "c", tool, &json!({}))).expect(tool);
            assert!(refusal.is_error && refusal.text.contains("refused"));
        }
        assert_eq!(*asked.borrow(), ["write", "edit", "shell"]);
    }

    #[test]
    fn allowed_runs_and_plan_first_is_not_asked() {
        let asked = Rc::new(RefCell::new(Vec::new()));
        let mut dir = TestDir::new();
        dir.ctx.approver = Some(answering(Approval::Allowed, asked.clone()));
        assert!(block_on(check(&dir.ctx, "c", "write", &json!({}))).is_none());
        dir.ctx.read_only = true;
        assert!(block_on(check(&dir.ctx, "c", "shell", &json!({}))).is_none());
        assert_eq!(asked.borrow().len(), 1);
    }

    #[test]
    fn without_an_approver_everything_runs() {
        let dir = TestDir::new();
        assert!(block_on(check(&dir.ctx, "c", "shell", &json!({ "command": "dir" }))).is_none());
    }

    #[test]
    fn cancelled_says_it_did_not_run() {
        let refusal = refusal_for(Approval::Cancelled, "edit").unwrap();
        assert!(refusal.is_error && refusal.text.contains("did not run"));
    }
}
