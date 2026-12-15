// Mirai's crate root; filters.rs and scorer.rs are ported from rscode (see their headers).
//! VS Code's Quick Open fuzzy scorer: ranks items by their label (a file name), description (its folder) and
//! path, the way VS Code's "Go to file" does.

pub mod filters;
mod paths;
pub mod scorer;

pub use filters::Matches;
pub use paths::{rank_paths, PathMatch};
pub use scorer::{compare_item_scores, prepare_query, score_item_uncached, ItemScore, PreparedQuery, ScorerItem};
