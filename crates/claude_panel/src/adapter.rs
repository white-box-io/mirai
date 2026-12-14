//! How a leader CLI session (Claude Code, Codex, OpenCode, Kiro, Antigravity, Cline) starts and reaches mirai-mcp.
//! Each CLI gets the MIRAI library servers assigned to its project, all as HTTP endpoints.

use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::path::PathBuf;

use agent::mcp_router::ServerEntry;

mod leader_types;
pub use leader_types::*;
mod command;
pub use command::*;
mod codex_opencode;
use codex_opencode::*;
mod kiro_cline;
use kiro_cline::*;
mod freebuff_launch;
use freebuff_launch::*;
mod antigravity;
use antigravity::*;
#[cfg(test)]
mod tests;
