use super::*;

pub(super) fn new_slot(spec: AgentSpec) -> Arc<AgentSlot> {
    let limit = spec.limit.clone();
    Arc::new(AgentSlot {
        spec,
        status: Mutex::new(AgentStatus::new(limit)),
        hidden: std::sync::atomic::AtomicBool::new(false),
        connection: RwLock::new(None),
        state_changed: tokio::sync::Notify::new(),
    })
}

/// Locks a std mutex; a lock poisoned by a panic elsewhere is used as it is instead of crashing the caller.
pub trait LockRecovering<T> {
    fn lock_recovering(&self) -> std::sync::MutexGuard<'_, T>;
}

impl<T> LockRecovering<T> for Mutex<T> {
    fn lock_recovering(&self) -> std::sync::MutexGuard<'_, T> {
        self.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl AgentSlot {
    pub fn locked_status(&self) -> std::sync::MutexGuard<'_, AgentStatus> {
        self.status.lock_recovering()
    }

    pub(super) fn announce_state_change(&self) {
        self.state_changed.notify_waiters();
    }
}

/// A process whose agents have all been idle this long is stopped; the next task starts it again.
pub fn should_stop(idle_for: Duration) -> bool {
    idle_for > IDLE_STOP_AFTER
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum IdleAction {
    Nothing,
    Freeze,
    Stop,
}

/// What to do with an idle process. A kept-warm account is never frozen or stopped;
/// a process that holds a spare session is never stopped.
pub fn idle_action(idle_for: Duration, burns_cpu_while_idle: bool, kept_warm: bool, holds_spare: bool) -> IdleAction {
    if kept_warm {
        return IdleAction::Nothing;
    }
    if should_stop(idle_for) && !holds_spare {
        return IdleAction::Stop;
    }
    if idle_for > FREEZE_AFTER || burns_cpu_while_idle {
        return IdleAction::Freeze;
    }
    IdleAction::Nothing
}

/// When a limit message says the account is back, as ISO-8601 UTC. Knows Codex ("try again at Nov 28th, 2026
/// 12:21 PM", local time) and monthly limits ("return next month" → the 1st of next month).
pub fn reset_from_limit_message(text: &str) -> Option<String> {
    use chrono::{Datelike, TimeZone};
    let lowered = text.to_lowercase();
    if lowered.contains("next month") {
        let today = chrono::Utc::now().date_naive();
        let (year, month) = if today.month() == 12 { (today.year() + 1, 1) } else { (today.year(), today.month() + 1) };
        let first = chrono::NaiveDate::from_ymd_opt(year, month, 1)?.and_hms_opt(0, 0, 0)?;
        return Some(crate::settings::iso_utc_from_seconds(first.and_utc().timestamp().max(0) as u64));
    }
    let start = lowered.find("try again at ")? + "try again at ".len();
    let when: String = text[start..].split(['.', '\n']).next()?.to_string();
    let without_ordinal = |word: &str| if word.starts_with(|first: char| first.is_ascii_digit()) { word.trim_end_matches(|letter: char| letter.is_ascii_alphabetic()).to_string() } else { word.to_string() };
    let cleaned = when.replace(',', "").split_whitespace().map(without_ordinal).collect::<Vec<_>>().join(" ");
    let local = chrono::NaiveDateTime::parse_from_str(&cleaned, "%b %d %Y %I:%M %p").ok()?;
    let seconds = chrono::Local.from_local_datetime(&local).single()?.timestamp();
    Some(crate::settings::iso_utc_from_seconds(seconds.max(0) as u64))
}

pub fn is_limit_message(text: &str) -> bool {
    let lowered = text.to_lowercase();
    // "main model ... is unavailable": Qoder's answer when the account's plan has no model left.
    ["usage limit", "rate limit", "quota", "monthly limit", "resource_exhausted", "insufficient credit", "model \"auto\" is unavailable"]
        .iter()
        .any(|phrase| lowered.contains(phrase))
}

#[derive(Debug, Default, Clone, Copy)]
pub struct PoolTotals {
    pub ready: usize,
    pub busy: usize,
    pub frozen: usize,
    pub down: usize,
    pub starting: usize,
    pub stopped: usize,
    /// Agents holding a spare session for the next new thread.
    pub warm: usize,
    pub ram_bytes: u64,
    pub cpu_percent: f32,
}

/// Per process: how long all its agents have been idle; None while any of them works or starts.
/// Counts a session being opened for as long as it lives (see `AgentStatus::opening_sessions`).
pub(super) struct OpeningSession(Arc<AgentSlot>);

impl OpeningSession {
    pub(super) fn start(slot: Arc<AgentSlot>) -> Self {
        slot.locked_status().opening_sessions += 1;
        Self(slot)
    }
}

impl Drop for OpeningSession {
    fn drop(&mut self) {
        let mut status = self.0.locked_status();
        status.opening_sessions = status.opening_sessions.saturating_sub(1);
        status.last_active = Instant::now();
    }
}

pub(super) fn idle_time_per_process(agents: &[Arc<AgentSlot>]) -> HashMap<u32, Option<Duration>> {
    let mut idle = HashMap::new();
    for slot in agents {
        let status = slot.locked_status();
        let Some(pid) = status.pid else { continue };
        let this_idle = match status.state {
            AgentState::Ready | AgentState::Frozen if status.opening_sessions > 0 => None,
            AgentState::Ready | AgentState::Frozen => Some(status.last_active.elapsed()),
            AgentState::Down | AgentState::Stopped => continue,
            AgentState::Busy | AgentState::Starting => None,
        };
        let entry = idle.entry(pid).or_insert(this_idle);
        *entry = match (*entry, this_idle) {
            (Some(known), Some(this)) => Some(known.min(this)),
            _ => None,
        };
    }
    idle
}

pub(super) fn mark_ready(slot: &AgentSlot, started_at: Instant) {
    let mut status = slot.locked_status();
    status.state = AgentState::Ready;
    status.start_time_ms = Some(started_at.elapsed().as_millis());
    status.ready_since = Some(Instant::now());
    status.last_active = Instant::now();
    status.trimmed = false;
    drop(status);
    slot.announce_state_change();
}

/// False when the slot no longer runs the process that sent an event (it was stopped or replaced).
pub(super) fn is_current_process(slot: &AgentSlot, source_pid: u32) -> bool {
    slot.locked_status().pid == Some(source_pid)
}

pub(super) fn set_state(slot: &AgentSlot, state: AgentState) {
    slot.locked_status().state = state;
    slot.announce_state_change();
}
