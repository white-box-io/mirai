use std::path::{Path, PathBuf};
use std::time::Duration;

use tokio::sync::watch;

use super::store::try_take_slot;
use super::window::Decision;
use crate::provider::ProviderError;

const WINDOW: Duration = Duration::from_secs(60);

#[derive(Debug, Clone)]
pub struct RateLimiter {
    state_file: PathBuf,
    allowed: usize,
    window: Duration,
    display_name: String,
    limit: u32,
}

impl RateLimiter {
    pub fn new(state_dir: &Path, provider_id: &str, limit: u32, display_name: &str) -> Self {
        Self {
            state_file: state_dir.join(format!("{provider_id}.json")),
            allowed: super::allowed_requests(limit) as usize,
            window: WINDOW,
            display_name: display_name.to_string(),
            limit,
        }
    }

    #[cfg(test)]
    fn with_window(mut self, window: Duration, allowed: usize) -> Self {
        self.window = window;
        self.allowed = allowed;
        self
    }

    /// Returns when this request fits the limit. `notice` gets one message per wait.
    pub async fn acquire(
        &self,
        cancel: &mut watch::Receiver<bool>,
        notice: &mut dyn FnMut(String),
    ) -> Result<(), ProviderError> {
        loop {
            let decision = try_take_slot(&self.state_file, self.allowed, self.window).unwrap_or(Decision::Go);
            let Decision::Wait(delay) = decision else { return Ok(()) };
            notice(self.wait_message(delay));
            tokio::select! {
                _ = cancel.wait_for(|cancelled| *cancelled) => return Err(ProviderError::Cancelled),
                _ = tokio::time::sleep(delay) => {}
            }
        }
    }

    fn wait_message(&self, delay: Duration) -> String {
        let seconds = delay.as_secs_f64().ceil() as u64;
        format!("Waiting {seconds} s for {}'s {} requests/min limit...\n", self.display_name, self.limit)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;

    fn temp_state_dir() -> PathBuf {
        static NEXT_DIR: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let serial = NEXT_DIR.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let unique = format!("mirai-rate-test-{}-{}-{serial}", std::process::id(), super::super::store::now_millis());
        std::env::temp_dir().join(unique)
    }

    #[tokio::test(flavor = "current_thread")]
    async fn two_limiters_share_one_window() {
        let dir = temp_state_dir();
        let window = Duration::from_millis(600);
        let first = RateLimiter::new(&dir, "nvidia", 40, "NVIDIA").with_window(window, 3);
        let second = RateLimiter::new(&dir, "nvidia", 40, "NVIDIA").with_window(window, 3);
        let (_cancel_sender, mut cancel) = watch::channel(false);
        let mut notices: Vec<String> = Vec::new();
        let started = Instant::now();

        for turn in 0..5 {
            let limiter = if turn % 2 == 0 { &first } else { &second };
            limiter.acquire(&mut cancel, &mut |message| notices.push(message)).await.unwrap();
        }

        assert!(started.elapsed() >= window, "4th and 5th acquires must wait");
        assert!(started.elapsed() < Duration::from_secs(10), "waits must stay bounded");
        assert!(!notices.is_empty());
        assert!(notices[0].contains("NVIDIA's 40 requests/min"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn cancel_ends_the_wait() {
        let dir = temp_state_dir();
        let limiter = RateLimiter::new(&dir, "nvidia", 40, "NVIDIA").with_window(Duration::from_secs(30), 1);
        let (cancel_sender, mut cancel) = watch::channel(false);
        limiter.acquire(&mut cancel, &mut |_| {}).await.unwrap();
        cancel_sender.send(true).unwrap();
        let result = limiter.acquire(&mut cancel, &mut |_| {}).await;
        assert_eq!(result, Err(ProviderError::Cancelled));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
