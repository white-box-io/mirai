//! Pure helpers that save tokens: a repo outline, trimmed tool output, a token estimate and file deltas.

pub mod answer_cache;
pub mod file_delta;
pub mod lessons;
pub mod output_trim;
pub mod repo_cache;
pub mod repo_map;
pub mod saved_outputs;
pub mod symbol_source;
pub mod symbols;
pub mod tokens;

pub use file_delta::{DeltaTracker, Sent};
pub use output_trim::trim;
pub use repo_map::RepoMap;
pub use tokens::estimate;
