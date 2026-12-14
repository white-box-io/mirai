use super::*;

/// A running turn with no session update this long is ended as failed.
const SILENT_LIMIT: Duration = Duration::from_secs(10 * 60);
const SILENT_MESSAGE: &str = "Agent went silent for 10 min; stopped.";

fn is_silent_too_long(since_last_update: Duration, limit: Duration) -> bool {
    since_last_update >= limit
}

impl Hub {
    /// Ends turns whose agent sent nothing for `SILENT_LIMIT`, through the normal turn-failure path.
    pub(crate) fn stop_silent_turns(&mut self) {
        let silent: Vec<usize> = (0..self.threads.len())
            .filter(|&index| {
                let thread = &self.threads[index];
                thread.state == ThreadState::Running && is_silent_too_long(thread.last_activity.elapsed(), SILENT_LIMIT)
            })
            .collect();
        for thread_index in silent {
            let thread = &self.threads[thread_index];
            let (generation, stop) = (thread.turn_generation, self.stop_signals.get(&thread.id).cloned());
            self.on_turn_done(thread_index, generation, Some(SILENT_MESSAGE.to_string()));
            if let Some(stop) = stop {
                stop.notify_one();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn silent_only_at_or_after_the_limit() {
        assert!(!is_silent_too_long(Duration::from_secs(599), SILENT_LIMIT));
        assert!(is_silent_too_long(Duration::from_secs(600), SILENT_LIMIT));
        assert!(is_silent_too_long(Duration::from_secs(3600), SILENT_LIMIT));
    }
}
