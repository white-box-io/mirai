use std::rc::Rc;

use serde_json::Value;

use super::context::{ToolContext, ToolOutput};
use super::read_only_gate::refusal;
use super::{edit, glob, grep, read, shell, write};
use crate::mcp::McpToolSet;
use crate::provider::ToolSpec;

/// The built-in tools, plus the session's MCP tools when it has any.
#[derive(Debug, Clone, Default)]
pub struct ToolRegistry {
    mcp: Option<Rc<McpToolSet>>,
}

impl ToolRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_mcp(mcp: Rc<McpToolSet>) -> Self {
        Self { mcp: Some(mcp) }
    }

    pub fn specs(&self) -> Vec<ToolSpec> {
        let mut specs = vec![read::spec(), write::spec(), edit::spec(), grep::spec(), glob::spec(), shell::spec()];
        if let Some(mcp) = &self.mcp {
            specs.extend(mcp.specs());
        }
        specs
    }

    pub async fn run(&self, name: &str, args: Value, ctx: &ToolContext) -> ToolOutput {
        if let Some(refusal) = refusal(name, ctx.read_only) {
            return refusal;
        }
        match name {
            "read" => read::run(args, ctx).await,
            "write" => write::run(args, ctx).await,
            "edit" => edit::run(args, ctx).await,
            "grep" => grep::run(args, ctx).await,
            "glob" => glob::run(args, ctx).await,
            "shell" => shell::run(args, ctx).await,
            other => match &self.mcp {
                Some(mcp) => mcp.run(other, args, ctx).await.unwrap_or_else(|| unknown_tool(other)),
                None => unknown_tool(other),
            },
        }
    }
}

fn unknown_tool(name: &str) -> ToolOutput {
    ToolOutput::error(format!("unknown tool '{name}'"))
}
