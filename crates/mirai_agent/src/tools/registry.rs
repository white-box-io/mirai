use serde_json::Value;

use super::context::{ToolContext, ToolOutput};
use super::{edit, glob, grep, read, shell, write};
use crate::provider::ToolSpec;

#[derive(Debug, Clone, Copy, Default)]
pub struct ToolRegistry;

impl ToolRegistry {
    pub fn new() -> Self {
        Self
    }

    pub fn specs(&self) -> Vec<ToolSpec> {
        vec![read::spec(), write::spec(), edit::spec(), grep::spec(), glob::spec(), shell::spec()]
    }

    pub async fn run(&self, name: &str, args: Value, ctx: &ToolContext) -> ToolOutput {
        match name {
            "read" => read::run(args, ctx).await,
            "write" => write::run(args, ctx).await,
            "edit" => edit::run(args, ctx).await,
            "grep" => grep::run(args, ctx).await,
            "glob" => glob::run(args, ctx).await,
            "shell" => shell::run(args, ctx).await,
            unknown => ToolOutput::error(format!("unknown tool '{unknown}'")),
        }
    }
}
