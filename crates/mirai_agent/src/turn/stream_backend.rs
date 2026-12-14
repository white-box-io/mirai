use std::time::Duration;

use super::turn_loop::ChatBackend;
use crate::provider::rate_limit::RateLimiter;
use crate::provider::{CancelSignal, ChatMessage, ProviderConfig, ProviderError, StreamEvent, ToolSpec, stream_chat};

const RATE_LIMIT_RETRY_SECONDS: [u64; 3] = [15, 30, 30];
const MAX_RETRY_AFTER_SECONDS: u64 = 60;

#[derive(Default)]
pub struct StreamBackend {
    limiter: Option<RateLimiter>,
}

impl StreamBackend {
    pub fn with_limiter(limiter: Option<RateLimiter>) -> Self {
        Self { limiter }
    }

    async fn wait_for_slot(&self, cancel: &mut CancelSignal, on_event: &mut dyn FnMut(StreamEvent)) -> Result<(), ProviderError> {
        let Some(limiter) = &self.limiter else { return Ok(()) };
        limiter.acquire(cancel, &mut |notice| on_event(StreamEvent::ReasoningDelta(notice))).await
    }
}

impl ChatBackend for StreamBackend {
    async fn chat(
        &mut self,
        config: &ProviderConfig,
        messages: &[ChatMessage],
        tools: &[ToolSpec],
        max_tokens: u32,
        mut cancel: CancelSignal,
        on_event: &mut dyn FnMut(StreamEvent),
    ) -> Result<(), ProviderError> {
        let mut retries_used = 0;
        loop {
            self.wait_for_slot(&mut cancel, on_event).await?;
            let result = stream_chat(config, messages, tools, max_tokens, cancel.clone(), |event| on_event(event)).await;
            let Err(ProviderError::RateLimited { retry_after_secs }) = result else { return result };
            let Some(table_seconds) = RATE_LIMIT_RETRY_SECONDS.get(retries_used) else { return result };
            let seconds = retry_wait_seconds(retry_after_secs, *table_seconds);
            retries_used += 1;
            on_event(StreamEvent::ReasoningDelta(format!("Server said rate limited. Retrying in {seconds} s...\n")));
            sleep_unless_cancelled(&mut cancel, Duration::from_secs(seconds)).await?;
        }
    }
}

fn retry_wait_seconds(retry_after_secs: Option<u64>, table_seconds: u64) -> u64 {
    retry_after_secs.map_or(table_seconds, |seconds| seconds.min(MAX_RETRY_AFTER_SECONDS))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn server_wait_wins_but_is_capped() {
        assert_eq!(retry_wait_seconds(None, 15), 15);
        assert_eq!(retry_wait_seconds(Some(5), 15), 5);
        assert_eq!(retry_wait_seconds(Some(500), 15), 60);
    }
}

async fn sleep_unless_cancelled(cancel: &mut CancelSignal, delay: Duration) -> Result<(), ProviderError> {
    tokio::select! {
        _ = cancel.wait_for(|cancelled| *cancelled) => Err(ProviderError::Cancelled),
        _ = tokio::time::sleep(delay) => Ok(()),
    }
}
