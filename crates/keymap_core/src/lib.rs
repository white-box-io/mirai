// Mirai's keybinding core; context_key.rs is ported from rscode (see its header), the rest is Mirai's.
//! VS Code style keyboard shortcuts without GPUI: `when` clauses, VS Code key text, keybindings.json and the
//! resolver that puts the user's entries over the defaults.

pub mod aliases;
pub mod context_key;
pub mod keys;
pub mod resolve;
pub mod user_file;

pub use context_key::{Context, Expr, Os};
pub use resolve::{DefaultBinding, Resolved, ResolvedBinding, Source, resolve};
pub use user_file::{UserBinding, read_user_file};
