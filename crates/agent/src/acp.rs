//! Agent connection over stdio JSON-RPC 2.0. Speaks two dialects:
//! - ACP (Agent Client Protocol): Kiro, Qoder, OpenCode, Antigravity.
//! - Codex app-server: translated here into ACP-shaped session updates,
//!   so the rest of the app only ever sees one kind of event.
//! Agents ask us for permission and files; we answer so they never wait on a human.
//! A thread you started yourself can run in Ask mode, forwarding permission requests to the UI.

use anyhow::{anyhow, Context, Result};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::{mpsc, oneshot, Mutex};

use crate::attachments::{self, Attachment};
use crate::mcp_router::MiraiCaller;
use crate::runas;
use crate::settings::{AgentSpec, Protocol};

mod events;
pub use events::*;
mod permissions;
pub use permissions::*;
mod codex_models;
pub use codex_models::*;
mod connection;
pub use connection::*;
mod session_info;
use session_info::*;
mod reader;
use reader::*;
mod codex_translation;
use codex_translation::*;
mod requests;
use requests::*;
#[cfg(test)]
mod tests;
