//! Phase 3 tools: clone and analyse a site. Each tool lives in its own file; page work is done by the scripts in `scripts/`.
//!
//! - `save_page`, `crawl`: copy a page or a whole site for offline use (`rewrite`, `asset_names`, `links` are their pure parts).
//! - `tokens`, `components`, `tech_stack`: read the page's design and technology.
//! - `shots`, `compare`: screenshots at several widths and a pixel check of a clone (`pixel_diff`, `tokens_diff`).

mod asset_names;
mod catalog;
mod compare;
mod components;
mod crawl;
mod links;
mod page_script;
mod pixel_diff;
mod rewrite;
mod save_page;
mod shots;
mod tech_stack;
mod tokens;
mod tokens_diff;

use serde_json::Value;

pub use catalog::tool_list;

/// Runs a clone-and-analyse tool; None when `name` is not one of them.
pub(super) async fn run(name: &str, arguments: &Value) -> Option<Value> {
    let answer = match name {
        "browser_save_page" => save_page::run(arguments).await,
        "browser_crawl" => crawl::run(arguments).await,
        "browser_design_tokens" => tokens::run().await,
        "browser_components" => components::run().await,
        "browser_responsive_shots" => shots::run(arguments).await,
        "browser_tech_stack" => tech_stack::run().await,
        "browser_compare" => compare::run(arguments).await,
        _ => return None,
    };
    Some(answer)
}
