//! mirai-mcp tools: their list, and how each call reaches the hub.

use anyhow::Result;
use hub::{ChainStep, HubCall, HubHandle, ProjectCall};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

const WAIT_LIMIT: Duration = Duration::from_secs(600);

mod schemas;
pub use schemas::*;
mod tasks;
pub use tasks::*;
mod roadmap;
mod team;
mod inbox;
mod settings_tools;
pub(crate) use settings_tools::*;
mod dispatch;
pub use dispatch::*;
