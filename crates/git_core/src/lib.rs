//! Git CLI helpers with no UI dependencies.
//! Extracted from `git_panel` (git_cli.rs, git_ops.rs). `git_panel` can re-export these later.

pub mod cli;
pub mod branch;
pub mod ops;
pub mod timeout;

pub use cli::{Branch, BranchStatus, ChangeKind, ChangedFile, StatusReport};
