//! VS Code fuzzy scoring, ported from `vs/base/common/filters.ts`. Positions are Rust `char` indices (code points), not UTF-16 code units.

use std::cell::RefCell;

const MAX_LEN: usize = 128;
const SCORE_MIN: f64 = f64::MIN;
const DIAG: i32 = 1;
const LEFT: i32 = 2;
const LEFT_LEFT: i32 = 3;

mod types;
pub use types::*;
mod word_checks;
pub use word_checks::*;
mod scoring;
pub use scoring::*;
mod graceful;
pub use graceful::*;
#[cfg(test)]
mod tests;
