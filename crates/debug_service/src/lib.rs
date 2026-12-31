//! Debugger logic for Mirai, built on `vscode_debug`'s protocol client.
//!
//! - `breakpoints`: per-project breakpoints and exception filters in `.mirai/breakpoints.json`.
//! - `configs`: `.vscode/launch.json` (JSONC) with defaults when there is no file.
//! - `adapters`: adapter registry that runs an adapter's main JS with node.
//! - `service`: one `DebugService` per project; all work runs off the UI thread.

pub mod adapters;
pub mod breakpoints;
pub mod configs;
pub mod external;
pub mod service;

pub use events::{DebugEvent, Request, Scope, VerifiedBreakpoint, WatchResult};
pub use service::DebugService;

mod commands;
mod events;
mod session;
mod transport;
mod worker;
