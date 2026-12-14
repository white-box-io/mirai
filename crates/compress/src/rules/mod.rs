//! TOML rule engine ported from RTK `core/toml_filter.rs`, with the built-in rules embedded.

mod anchor;
mod apply;
mod compile;
mod registry;
mod schema;
#[cfg(test)]
mod verify;

pub use apply::apply_rule;
pub use registry::{builtin_rule_count, find_builtin_rule};
