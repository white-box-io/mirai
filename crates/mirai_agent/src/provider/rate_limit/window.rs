use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Go,
    Wait(Duration),
}

pub fn recent_only(timestamps: &[u64], now_millis: u64, window: Duration) -> Vec<u64> {
    let window_millis = window.as_millis() as u64;
    timestamps.iter().copied().filter(|stamp| stamp.saturating_add(window_millis) > now_millis).collect()
}

pub fn decide(timestamps: &[u64], now_millis: u64, allowed: usize, window: Duration) -> Decision {
    let recent = recent_only(timestamps, now_millis, window);
    if recent.len() < allowed.max(1) {
        return Decision::Go;
    }
    let oldest = recent.iter().copied().min().unwrap_or(now_millis);
    let free_at = oldest + window.as_millis() as u64;
    Decision::Wait(Duration::from_millis(free_at.saturating_sub(now_millis)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOW: Duration = Duration::from_secs(60);

    #[::core::prelude::v1::test]
    fn empty_list_goes() {
        assert_eq!(decide(&[], 100_000, 3, WINDOW), Decision::Go);
    }

    #[::core::prelude::v1::test]
    fn under_limit_goes() {
        assert_eq!(decide(&[90_000, 95_000], 100_000, 3, WINDOW), Decision::Go);
    }

    #[::core::prelude::v1::test]
    fn at_limit_waits_for_oldest() {
        let decision = decide(&[70_000, 80_000, 90_000], 100_000, 3, WINDOW);
        assert_eq!(decision, Decision::Wait(Duration::from_millis(30_000)));
    }

    #[::core::prelude::v1::test]
    fn old_entries_are_dropped() {
        assert_eq!(decide(&[1_000, 2_000, 99_000], 100_000, 3, WINDOW), Decision::Go);
        assert_eq!(recent_only(&[1_000, 99_000], 100_000, WINDOW), vec![99_000]);
    }
}
