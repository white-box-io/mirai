//! Token and cost report across Claude Code, Codex and OpenCode, from each tool's own logs (the same sources T3
//! reads). Each log file is parsed once and its rows cached in `~/.mirai/usage.db`; a file is read again only when
//! its size or time changes. Cost: OpenCode's own figure when it has one, else an API-price estimate (`pricing.rs`).

mod pricing;
mod scan;
mod store;

pub use pricing::{Price, price_for};
pub use scan::refresh;
pub use store::{DayTotals, ModelTotals, ProviderTotals, Report, Totals, report};

/// One model call's tokens, grouped later by day, provider and model.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct UsageRow {
    /// Local day, yyyy-mm-dd.
    pub day: String,
    /// claude, codex or opencode.
    pub provider: String,
    pub model: String,
    /// Input tokens not read from cache.
    pub input: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    pub output: u64,
    /// Tool-reported cost (OpenCode); None = estimate from prices.
    pub reported_cost: Option<f64>,
}

impl UsageRow {
    pub fn total_tokens(&self) -> u64 {
        self.input + self.cache_read + self.cache_write + self.output
    }
}
