//! Spare sessions: one pre-created session per warm agent, handed to the next new thread
//! so the first reply does not wait for `session/new`. Pure bookkeeping; the pool creates the sessions.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use crate::acp::SessionInfo;

/// A spare nobody took for this long is dropped.
pub const SPARE_IDLE_LIMIT: Duration = Duration::from_secs(30 * 60);
/// At most this many accounts are kept warm: the default one plus two favourites.
pub const MAX_WARM_AGENTS: usize = 3;

pub struct SpareSession {
    pub cwd: String,
    /// Process the session lives in; a spare of a process that died is useless.
    pub pid: u32,
    pub info: SessionInfo,
    pub created: Instant,
    /// Thread id in the session's Mirai links; aliased to the real thread on handover.
    pub placeholder: String,
}

static PLACEHOLDER_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

pub fn new_placeholder() -> String {
    format!("spare-{}", PLACEHOLDER_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
}

/// Preparing a spare is given up after this many failures in a row.
pub const MAX_PREPARE_FAILURES: u32 = 5;
const PREPARE_BACKOFF_START: Duration = Duration::from_secs(30);
const PREPARE_BACKOFF_CAP: Duration = Duration::from_secs(10 * 60);

/// 30 s after the first failure, doubling, never more than 10 minutes.
fn prepare_backoff(failures: u32) -> Duration {
    let doubled = PREPARE_BACKOFF_START.saturating_mul(2u32.saturating_pow(failures.saturating_sub(1)));
    doubled.min(PREPARE_BACKOFF_CAP)
}

#[derive(Default)]
pub struct SpareStore {
    spares: HashMap<usize, SpareSession>,
    preparing: HashSet<usize>,
    /// Failed spare attempts in a row, and when the next one is allowed.
    prepare_failures: HashMap<usize, (u32, Instant)>,
}

impl SpareStore {
    /// The spare of this agent when it was made for this folder and is still fresh.
    pub fn take(&mut self, agent_index: usize, cwd: &str, now: Instant) -> Option<SpareSession> {
        let fits = self.spares.get(&agent_index).is_some_and(|spare| spare.cwd == cwd && !is_stale(spare, now));
        if fits { self.spares.remove(&agent_index) } else { None }
    }

    pub fn put(&mut self, agent_index: usize, spare: SpareSession) {
        self.prepare_failures.remove(&agent_index);
        self.spares.insert(agent_index, spare);
    }

    /// Counts a failed attempt; returns how many failed in a row. Later attempts wait (see `begin_prepare`).
    pub fn record_prepare_failure(&mut self, agent_index: usize, now: Instant) -> u32 {
        let failures = self.prepare_failures.get(&agent_index).map_or(0, |(failures, _)| *failures) + 1;
        self.prepare_failures.insert(agent_index, (failures, now + prepare_backoff(failures)));
        failures
    }

    /// Allows preparing again, e.g. after the account was restarted or the warm setting changed.
    pub fn reset_prepare_failures(&mut self, agent_index: usize) {
        self.prepare_failures.remove(&agent_index);
    }

    fn prepare_blocked(&self, agent_index: usize, now: Instant) -> bool {
        self.prepare_failures.get(&agent_index).is_some_and(|(failures, next_allowed)| *failures >= MAX_PREPARE_FAILURES || now < *next_allowed)
    }

    /// True when the caller may start preparing: no fresh spare for this folder, none in the making,
    /// and no recent failure still backing off.
    pub fn begin_prepare(&mut self, agent_index: usize, cwd: &str, now: Instant) -> bool {
        let has_fresh = self.spares.get(&agent_index).is_some_and(|spare| spare.cwd == cwd && !is_stale(spare, now));
        if has_fresh || self.preparing.contains(&agent_index) || self.prepare_blocked(agent_index, now) {
            return false;
        }
        self.preparing.insert(agent_index);
        true
    }

    pub fn end_prepare(&mut self, agent_index: usize) {
        self.preparing.remove(&agent_index);
    }

    /// Removes spares past the idle limit; returns the agents they belonged to.
    pub fn expire(&mut self, now: Instant) -> Vec<usize> {
        let stale: Vec<usize> = self.spares.iter().filter(|(_, spare)| is_stale(spare, now)).map(|(&agent_index, _)| agent_index).collect();
        for agent_index in &stale {
            self.spares.remove(agent_index);
        }
        stale
    }

    pub fn drop_agent(&mut self, agent_index: usize) {
        self.spares.remove(&agent_index);
    }

    pub fn clear(&mut self) {
        self.spares.clear();
    }

    /// The session info of this agent's spare, left in place (any folder: model lists do not depend on it).
    pub fn peek_info(&self, agent_index: usize) -> Option<SessionInfo> {
        self.spares.get(&agent_index).map(|spare| spare.info.clone())
    }

    pub fn has(&self, agent_index: usize) -> bool {
        self.spares.contains_key(&agent_index)
    }

    pub fn count(&self) -> usize {
        self.spares.len()
    }
}

fn is_stale(spare: &SpareSession, now: Instant) -> bool {
    now.saturating_duration_since(spare.created) > SPARE_IDLE_LIMIT
}

/// A kept-warm account is started again at most this many times in a row.
pub const MAX_RESTART_TRIES: u32 = 3;

fn restart_backoff(tries: u32) -> Duration {
    Duration::from_secs(5 * 2u64.pow(tries))
}

/// Start attempts of kept-warm accounts: when the next one is allowed, and when to give up.
#[derive(Default)]
pub struct RestartTracker {
    attempts: HashMap<usize, (u32, Instant)>,
}

impl RestartTracker {
    /// True when the account may be started now; records the attempt.
    pub fn begin_attempt(&mut self, agent_index: usize, now: Instant) -> bool {
        let (tries, next_allowed) = self.attempts.get(&agent_index).copied().unwrap_or((0, now));
        if tries >= MAX_RESTART_TRIES || now < next_allowed {
            return false;
        }
        self.attempts.insert(agent_index, (tries + 1, now + restart_backoff(tries)));
        true
    }

    pub fn gave_up(&self, agent_index: usize) -> bool {
        self.attempts.get(&agent_index).is_some_and(|(tries, _)| *tries >= MAX_RESTART_TRIES)
    }

    /// The account runs again: the next failure starts counting from zero.
    pub fn reset(&mut self, agent_index: usize) {
        self.attempts.remove(&agent_index);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spare_for(cwd: &str, created: Instant) -> SpareSession {
        SpareSession { cwd: cwd.to_string(), pid: 1, info: SessionInfo::default(), created, placeholder: new_placeholder() }
    }

    #[test]
    fn handover_needs_the_same_folder() {
        let now = Instant::now();
        let mut store = SpareStore::default();
        store.put(0, spare_for("F:\\a", now));
        assert!(store.take(0, "F:\\b", now).is_none());
        assert!(store.take(0, "F:\\a", now).is_some());
        assert!(store.take(0, "F:\\a", now).is_none(), "a spare is handed over once");
    }

    #[test]
    fn stale_spare_is_not_handed_over_and_expires() {
        let created = Instant::now();
        let later = created + SPARE_IDLE_LIMIT + Duration::from_secs(1);
        let mut store = SpareStore::default();
        store.put(1, spare_for("F:\\a", created));
        assert!(store.take(1, "F:\\a", later).is_none());
        assert_eq!(store.expire(later), vec![1]);
        assert_eq!(store.count(), 0);
    }

    #[test]
    fn fresh_spare_survives_expiry() {
        let created = Instant::now();
        let mut store = SpareStore::default();
        store.put(2, spare_for("F:\\a", created));
        assert!(store.expire(created + Duration::from_secs(60)).is_empty());
        assert!(store.has(2));
    }

    #[test]
    fn restarts_back_off_and_stop_after_three_tries() {
        let start = Instant::now();
        let mut tracker = RestartTracker::default();
        assert!(tracker.begin_attempt(0, start));
        assert!(!tracker.begin_attempt(0, start + Duration::from_secs(1)), "too early");
        assert!(tracker.begin_attempt(0, start + Duration::from_secs(6)));
        assert!(tracker.begin_attempt(0, start + Duration::from_secs(100)));
        assert!(tracker.gave_up(0));
        assert!(!tracker.begin_attempt(0, start + Duration::from_secs(10_000)));
        tracker.reset(0);
        assert!(tracker.begin_attempt(0, start + Duration::from_secs(10_000)));
    }

    #[::core::prelude::v1::test]
    fn failed_spares_back_off_double_and_stop_after_five() {
        let start = Instant::now();
        let mut store = SpareStore::default();
        assert_eq!(store.record_prepare_failure(0, start), 1);
        assert!(!store.begin_prepare(0, "F:\\a", start + Duration::from_secs(10)), "still backing off");
        assert!(store.begin_prepare(0, "F:\\a", start + Duration::from_secs(31)));
        store.end_prepare(0);
        assert_eq!(store.record_prepare_failure(0, start), 2);
        assert!(!store.begin_prepare(0, "F:\\a", start + Duration::from_secs(59)), "second wait is 60 s");
        for _ in 0..3 {
            store.record_prepare_failure(0, start);
        }
        assert!(!store.begin_prepare(0, "F:\\a", start + Duration::from_secs(100_000)), "gave up");
        store.reset_prepare_failures(0);
        assert!(store.begin_prepare(0, "F:\\a", start));
    }

    #[::core::prelude::v1::test]
    fn prepare_backoff_is_capped_at_ten_minutes() {
        assert_eq!(prepare_backoff(1), Duration::from_secs(30));
        assert_eq!(prepare_backoff(4), Duration::from_secs(240));
        assert_eq!(prepare_backoff(9), Duration::from_secs(600));
    }

    #[test]
    fn only_one_spare_is_prepared_at_a_time() {
        let now = Instant::now();
        let mut store = SpareStore::default();
        assert!(store.begin_prepare(0, "F:\\a", now));
        assert!(!store.begin_prepare(0, "F:\\a", now));
        store.end_prepare(0);
        store.put(0, spare_for("F:\\a", now));
        assert!(!store.begin_prepare(0, "F:\\a", now), "a fresh spare exists");
        assert!(store.begin_prepare(0, "F:\\b", now), "other folder needs its own spare");
    }
}
