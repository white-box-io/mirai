use super::*;

#[test]
fn reset_time_is_read_from_limit_messages() {
    let codex = "You've hit your usage limit. Upgrade to Plus, or try again at Nov 28th, 2026 12:21 PM.";
    let reset = reset_from_limit_message(codex).expect("codex time");
    assert!(reset.starts_with("2026-11-2"), "{reset}");
    let kiro = "You've reached your monthly usage limit. Please return next month to continue building.";
    assert!(reset_from_limit_message(kiro).is_some_and(|reset| reset.contains("-01T00:00:00")));
    assert_eq!(reset_from_limit_message("rate limit, slow down"), None);
}

#[test]
fn a_process_opening_a_session_is_never_idle() {
    let slot = new_slot(crate::settings::tests::dummy_agent("opencode-test", "opencode"));
    {
        let mut status = slot.locked_status();
        status.pid = Some(42);
        status.state = AgentState::Ready;
        status.last_active = Instant::now() - Duration::from_secs(600);
    }
    let opening = OpeningSession::start(slot.clone());
    assert_eq!(idle_time_per_process(&[slot.clone()]).get(&42).copied().flatten(), None);
    drop(opening);
    assert!(idle_time_per_process(&[slot]).get(&42).copied().flatten().is_some());
}

#[test]
fn an_exit_from_an_older_process_is_not_current() {
    let slot = new_slot(crate::settings::tests::dummy_agent("opencode-test", "opencode"));
    slot.locked_status().pid = Some(7);
    assert!(is_current_process(&slot, 7));
    assert!(!is_current_process(&slot, 6));
    slot.locked_status().pid = None;
    assert!(!is_current_process(&slot, 7));
}

#[test]
fn a_poisoned_status_lock_is_still_usable() {
    let slot = new_slot(crate::settings::tests::dummy_agent("opencode-test", "opencode"));
    let shared = slot.clone();
    let _ = std::thread::spawn(move || {
        let _guard = shared.locked_status();
        panic!("poison the lock");
    })
    .join();
    assert_eq!(slot.locked_status().state, AgentState::Stopped);
}

#[test]
fn quick_exits_stop_restarts_after_three() {
    let mut status = AgentStatus::new(None);
    status.ready_since = Some(Instant::now());
    assert!(note_exit(&mut status));
    assert!(note_exit(&mut status));
    assert!(!note_exit(&mut status));
    status.ready_since = Instant::now().checked_sub(STABLE_AFTER + Duration::from_secs(1));
    assert!(note_exit(&mut status));
    assert_eq!(status.quick_exits, 0);
}

#[test]
fn idle_agents_stop_after_twenty_minutes() {
    assert!(!should_stop(Duration::from_secs(20 * 60 - 1)));
    assert!(should_stop(Duration::from_secs(20 * 60 + 1)));
}

#[test]
fn kept_warm_accounts_are_never_frozen_or_stopped() {
    let long_idle = Duration::from_secs(3 * 60 * 60);
    assert_eq!(idle_action(long_idle, true, true, false), IdleAction::Nothing);
    assert_eq!(idle_action(long_idle, false, false, false), IdleAction::Stop);
    assert_eq!(idle_action(long_idle, false, false, true), IdleAction::Freeze);
    assert_eq!(idle_action(Duration::from_secs(60), true, false, false), IdleAction::Freeze);
    assert_eq!(idle_action(Duration::from_secs(10), false, false, false), IdleAction::Nothing);
}
