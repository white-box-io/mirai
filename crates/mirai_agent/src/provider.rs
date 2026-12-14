mod curl_transport;
mod error;
mod http_head;
pub mod limits;
pub mod openai_compat;
pub mod rate_limit;
mod reply_assembler;
pub mod sse;
pub mod types;

#[cfg(test)]
mod openai_compat_tests;

pub use error::ProviderError;
pub use limits::{estimate_tokens, pick_max_tokens};
pub use openai_compat::{CancelSignal, ProviderConfig, openrouter, stream_chat};
pub use types::{ChatMessage, StreamEvent, ToolCall, ToolSpec};
