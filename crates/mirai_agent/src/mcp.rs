//! MCP client for Mirai's own agent. It starts no servers: Mirai sends its shared MCP pool as ACP
//! `mcpServers` (the router at 127.0.0.1:10130 for the servers Mirai runs, plus http library servers),
//! the same list every other agent gets. A session connects on its first prompt, lists the tools and
//! adds them to the built-in ones as `mcp__<server>__<tool>`.

mod client;
mod http;
mod toolset;

pub use client::{McpServerConfig, servers_from_params};
pub use toolset::McpToolSet;
