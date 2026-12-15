//! Debugging for Mirai: VS Code's breakpoint model, sessions and launch.json (ported from rscode, Apache-2.0)
//! and Mirai's own Debug Adapter Protocol client that talks to an adapter over its stdin and stdout.

pub mod ansi;
pub mod dap;
pub mod launch;
pub mod model;
pub mod session;
pub mod uri;
