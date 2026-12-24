//! Language features the host provides to the editor: formatters, completion / hover / definition providers, and
//! the problems extensions report.

pub mod diagnostics;
pub mod formatting;
pub(crate) mod glob;
pub mod language;
pub mod registry;
