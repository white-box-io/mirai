//! Built-in MySQL support: connections to Live (server) and Local (XAMPP) databases. Run queries through
//! the `mysql.exe` CLI, never a Rust MySQL driver. Passwords come from secrets.db and go to mysql.exe as an
//! options file, never on a command line.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::process::{Command, Stdio};

use crate::remote::{run_ssh, shell_quote};
use crate::secrets;

mod connection_types;
pub use connection_types::*;
mod grid_decode;
pub use grid_decode::*;
#[cfg(test)]
mod repair_tests;
#[cfg(test)]
mod decode_tests;
mod client;
pub(crate) use client::*;
mod query_log;
pub use query_log::*;
mod queries;
pub use queries::*;
#[cfg(test)]
mod tests;
