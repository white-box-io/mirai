//! The one place a typed or queued prompt gets its `@table:` and `@fn:` mentions expanded.
//! (`@path` file attachments are read later, by the hub, for every prompt alike.)

use crate::{symbol_mentions, table_mentions};

pub fn has_expandable_mentions(prompt: &str) -> bool {
    !table_mentions::table_names_in(prompt).is_empty() || !symbol_mentions::mentions_in(prompt).is_empty()
}

/// Blocking: reads the database and the project outline. Run it off the UI thread.
pub fn expand(prompt: &str, folder: &str) -> String {
    symbol_mentions::expand_prompt(&table_mentions::expand_prompt(prompt, folder), folder)
}

/// Expands on the background executor, and only when the prompt has something to expand.
pub async fn expand_in_background(cx: &gpui_kit::AsyncApp, prompt: String, folder: String) -> String {
    if !has_expandable_mentions(&prompt) {
        return prompt;
    }
    cx.background_executor().spawn(async move { expand(&prompt, &folder) }).await
}
