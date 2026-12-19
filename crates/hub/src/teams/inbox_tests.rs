use agent::thread::{Thread, ThreadState};

use crate::Hub;

fn hub_with_busy_thread(session_id: &str) -> Hub {
    let (pool_events, _pool_events_reader) = tokio::sync::mpsc::unbounded_channel();
    let pool = agent::pool::Pool::new(Vec::new(), pool_events);
    let (messages, _messages_reader) = tokio::sync::mpsc::unbounded_channel();
    let mut hub = Hub::new(pool, messages, String::new());
    let mut thread = Thread::new(0, String::new());
    thread.id = format!("thread-{session_id}");
    thread.session_id = Some(session_id.into());
    thread.state = ThreadState::Running;
    hub.threads.push(thread);
    hub
}

fn inbox_exists(session_id: &str) -> bool {
    paths::inbox_file(session_id).exists()
}

#[test]
fn busy_thread_gets_the_message_in_live_inbox_and_file() {
    let session_id = "inbox-test-busy";
    let mut hub = hub_with_busy_thread(session_id);
    let thread_id = hub.threads[0].id.clone();
    hub.send_team_message(thread_id.clone(), "API wrote".into());
    hub.send_message(thread_id, "also this".into());
    assert_eq!(hub.threads[0].live_inbox.len(), 2);
    assert_eq!(hub.threads[0].follow_ups.len(), 2);
    assert!(hub.threads[0].live_inbox[0].from_team && !hub.threads[0].live_inbox[1].from_team);
    assert!(inbox_exists(session_id));
    hub.settle_live_inbox(0, true);
}

#[test]
fn file_taken_by_the_hook_clears_the_inbox_on_tick() {
    let session_id = "inbox-test-tick";
    let mut hub = hub_with_busy_thread(session_id);
    let thread_id = hub.threads[0].id.clone();
    hub.send_message(thread_id, "look at this".into());
    std::fs::remove_file(paths::inbox_file(session_id)).unwrap();
    hub.sync_live_inboxes();
    assert!(hub.threads[0].live_inbox.is_empty());
    assert!(hub.threads[0].follow_ups.is_empty());
}

#[test]
fn turn_end_moves_leftovers_to_follow_ups_and_deletes_the_file() {
    let session_id = "inbox-test-end";
    let mut hub = hub_with_busy_thread(session_id);
    let thread_id = hub.threads[0].id.clone();
    hub.send_team_message(thread_id, "late post".into());
    hub.settle_live_inbox(0, true);
    assert!(hub.threads[0].live_inbox.is_empty());
    assert_eq!(hub.threads[0].follow_ups, ["late post"]);
    assert!(!inbox_exists(session_id));
}

#[test]
fn mcp_take_drains_the_inbox_and_the_follow_ups() {
    let session_id = "inbox-test-take";
    let mut hub = hub_with_busy_thread(session_id);
    let thread_id = hub.threads[0].id.clone();
    hub.send_team_message(thread_id.clone(), "API wrote".into());
    let block = hub.take_inbox(&thread_id).unwrap();
    assert!(block.contains("[Team room, new while you worked]\n- API wrote"));
    assert!(hub.threads[0].follow_ups.is_empty() && !inbox_exists(session_id));
    assert!(hub.take_inbox(&thread_id).is_none());
}
