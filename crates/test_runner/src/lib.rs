//! Test discovery and running for Rust (cargo test), PHPUnit and JS (vitest/jest).
//! No GPUI or UI dependencies; callers drive it from a background thread.

mod discovery;
mod job;
mod model;
mod parsers;
mod runner;
mod xml;

pub use discovery::{discover, discover_fresh, Discovery};
pub use model::{
    RunSummary, RunTarget, TestEvent, TestFailure, TestKind, TestLocation, TestNode, TestOutcome,
    TestState,
};
pub use runner::{run, RunHandle};
