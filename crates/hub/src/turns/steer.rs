//! Messages sent while a turn runs: queued for its end, handed to the running turn, or sent after a soft stop.
//! A message stays in `follow_ups` until it is delivered; while the agent is asked to take it, nothing else sends it.

use super::*;
use crate::calls::error;
use crate::teams::{drop_delivered, offer_inbox};
use agent::thread::{LiveItem, SteerState};
use serde_json::{Value, json};

const USER_HEADER: &str = "[New message from the user while you worked. Take it into account and continue the task.]";
const TEAM_HEADER: &str = "[Team room, new while you worked. Take it into account and continue the task.]";

/// What waits to be sent once the agent has answered about the messages offered to it.
pub(crate) enum AfterSteer {
    Everything,
    LiveOnly,
}

fn completes_a_tool(update: &Value) -> bool {
    let kind = update.get("sessionUpdate").and_then(Value::as_str);
    let status = update.get("status").and_then(Value::as_str);
    matches!(kind, Some("tool_call" | "tool_call_update")) && matches!(status, Some("completed" | "failed"))
}

/// True when one was there to remove.
fn remove_first(messages: &mut Vec<String>, text: &str) -> bool {
    let Some(position) = messages.iter().position(|message| message == text) else { return false };
    messages.remove(position);
    true
}

/// Live messages that can be sent now, each matched to one follow-up.
fn waiting_live(follow_ups: &[String], live: &[LiveItem]) -> Vec<LiveItem> {
    let mut unmatched = follow_ups.to_vec();
    live.iter().filter(|item| remove_first(&mut unmatched, &item.text) && !item.is_sending()).cloned().collect()
}

/// The oldest live message, when it was never offered. A refused one holds back the later ones, to keep their order.
fn next_to_steer(follow_ups: &[String], live: &[LiveItem]) -> Option<usize> {
    let position = live.iter().position(|item| follow_ups.contains(&item.text))?;
    (live[position].steer == SteerState::Untried).then_some(position)
}

fn sending_position(live: &[LiveItem], text: &str) -> Option<usize> {
    live.iter().position(|item| item.is_sending() && item.text == text)
}

fn is_sending_any(thread: &Thread) -> bool {
    thread.live_inbox.iter().any(LiveItem::is_sending)
}

fn steer_text(item: &LiveItem) -> String {
    if item.from_team { format!("{TEAM_HEADER}\n\n{}", item.text) } else { item.text.clone() }
}

fn soft_stop_prompt(items: &[LiveItem], shown: &str) -> String {
    let header = if items.iter().all(|item| item.from_team) { TEAM_HEADER } else { USER_HEADER };
    format!("{header}\n\n{shown}")
}

impl Hub {
    /// Queues a message for a busy thread and offers it to the running turn.
    pub(crate) fn queue_follow_up(&mut self, thread_index: usize, text: String, from_team: bool) -> Value {
        let thread = &mut self.threads[thread_index];
        thread.follow_ups.push(text.clone());
        // A slash command only works as the start of its own turn.
        if !text.trim_start().starts_with('/') {
            thread.live_inbox.push(LiveItem::new(text, from_team));
        }
        self.try_steer_next(thread_index);
        offer_inbox(&mut self.threads[thread_index]);
        let thread = &self.threads[thread_index];
        let (thread_id, waiting) = (thread.id.clone(), thread.follow_ups.len());
        self.save();
        json!({ "threadId": thread_id, "sent": false, "queued": true, "waiting": waiting, "note": "thread is running; the message reaches it while it works, or is sent when the turn ends" })
    }

    /// A message that waits for the end of the turn; sent at once to an idle thread.
    pub(crate) fn queue_message(&mut self, thread_id: String, prompt: String) -> Value {
        let Some(thread_index) = self.thread_index_of(&thread_id) else { return error("no such thread") };
        if !self.threads[thread_index].is_busy() {
            return self.send_message(thread_id, prompt);
        }
        self.threads[thread_index].follow_ups.push(prompt);
        let waiting = self.threads[thread_index].follow_ups.len();
        self.save();
        json!({ "threadId": thread_id, "sent": false, "queued": true, "waiting": waiting })
    }

    /// Takes one queued message out, to edit or drop it.
    pub(crate) fn take_queued_message(&mut self, thread_id: &str, index: usize) -> Value {
        let Some(thread_index) = self.thread_index_of(thread_id) else { return error("no such thread") };
        let thread = &mut self.threads[thread_index];
        let Some(text) = thread.follow_ups.get(index).cloned() else { return error("no such queued message") };
        if !thread.waits_for_end(index) && sending_position(&thread.live_inbox, &text).is_some() {
            return error("this message is being sent to the agent");
        }
        thread.follow_ups.remove(index);
        self.forget_live_item(thread_index, &text);
        self.save();
        json!({ "threadId": thread_id, "text": text })
    }

    /// Sends one queued message now: into the running turn when the agent takes it, else after a soft stop.
    pub(crate) fn send_queued_now(&mut self, thread_id: &str, index: usize) -> Value {
        let Some(thread_index) = self.thread_index_of(thread_id) else { return error("no such thread") };
        let thread = &mut self.threads[thread_index];
        let Some(text) = thread.follow_ups.get(index).cloned() else { return error("no such queued message") };
        let is_live = !thread.waits_for_end(index);
        if is_live && sending_position(&thread.live_inbox, &text).is_some() {
            return json!({ "threadId": thread_id, "sending": true });
        }
        if !thread.is_busy() {
            thread.follow_ups.remove(index);
            self.forget_live_item(thread_index, &text);
            self.submit(thread_index, text);
            return json!({ "threadId": thread_id, "sent": true });
        }
        if !is_live {
            thread.live_inbox.push(LiveItem::new(text.clone(), false));
        }
        let Some(position) = thread.live_inbox.iter().position(|item| item.text == text && !item.is_sending()) else { return error("no such queued message") };
        thread.live_inbox[position].urgent = true;
        thread.live_inbox[position].steer = SteerState::Untried;
        if !self.steer_item(thread_index, position) {
            self.soft_stop(thread_index);
            offer_inbox(&mut self.threads[thread_index]);
        }
        self.save();
        json!({ "threadId": thread_id, "sending": true })
    }

    /// One message is offered at a time, so they arrive in the order you sent them.
    fn try_steer_next(&mut self, thread_index: usize) {
        let thread = &mut self.threads[thread_index];
        drop_delivered(thread);
        if is_sending_any(thread) {
            return;
        }
        if let Some(position) = next_to_steer(&thread.follow_ups, &thread.live_inbox) {
            self.steer_item(thread_index, position);
        }
    }

    /// False when no turn can be asked right now.
    fn steer_item(&mut self, thread_index: usize, position: usize) -> bool {
        let thread = &mut self.threads[thread_index];
        let running = thread.state == ThreadState::Running && thread.queued_prompt.is_none() && !thread.steering;
        let Some(session_id) = thread.session_id.clone() else { return false };
        let agent_index = thread.agent_index;
        if !running || agent_index >= self.pool.agent_count() {
            return false;
        }
        let item = &mut thread.live_inbox[position];
        item.steer = SteerState::Sending;
        item.in_file = false;
        let (text, outgoing) = (item.text.clone(), steer_text(item));
        let (thread_id, generation) = (thread.id.clone(), thread.turn_generation);
        offer_inbox(thread);
        let pool = self.pool.clone();
        let messages = self.messages.clone();
        tokio::spawn(async move {
            let taken = async { pool.wake(agent_index).await?.steer(&session_id, &outgoing).await }.await;
            let message = match taken {
                Ok(true) => HubMessage::Steered { thread_id, generation, text },
                Ok(false) => HubMessage::SteerFailed { thread_id, generation, text },
                Err(problem) => {
                    eprintln!("mirai: could not steer: {problem:#}");
                    HubMessage::SteerFailed { thread_id, generation, text }
                }
            };
            let _ = messages.send(message);
        });
        true
    }

    /// The agent took the message, even if the turn has ended since: it moves from the queue into the chat.
    pub(crate) fn on_steered(&mut self, thread_id: &str, generation: u64, text: String) {
        let Some(thread_index) = self.thread_index_of(thread_id) else { return };
        let thread = &mut self.threads[thread_index];
        let Some(position) = sending_position(&thread.live_inbox, &text) else { return };
        thread.live_inbox.remove(position);
        remove_first(&mut thread.follow_ups, &text);
        thread.push_steered(text);
        if generation != thread.turn_generation {
            thread.items.push(ChatItem::Note("delivered to the earlier turn".into()));
        }
        self.pending_answer_keys.remove(thread_id);
        self.try_steer_next(thread_index);
        self.finish_after_steer(thread_index);
        self.save();
    }

    pub(crate) fn on_steer_failed(&mut self, thread_id: &str, generation: u64, text: String) {
        let Some(thread_index) = self.thread_index_of(thread_id) else { return };
        let thread = &mut self.threads[thread_index];
        let Some(position) = sending_position(&thread.live_inbox, &text) else { return };
        thread.live_inbox[position].steer = SteerState::Refused;
        let urgent = thread.live_inbox[position].urgent;
        let same_turn = thread.state == ThreadState::Running && thread.turn_generation == generation;
        if same_turn {
            offer_inbox(thread);
        } else if !self.after_steer.contains_key(thread_id) {
            thread.live_inbox.remove(position);
        }
        if same_turn && urgent {
            self.soft_stop(thread_index);
        }
        self.try_steer_next(thread_index);
        self.finish_after_steer(thread_index);
        self.save();
    }

    /// A tool step ended: live messages the agent did not take make the turn stop, so they can go.
    pub(super) fn on_session_step(&mut self, thread_index: usize, update: &Value) {
        let thread = &self.threads[thread_index];
        if thread.state != ThreadState::Running || thread.live_inbox.is_empty() || !completes_a_tool(update) {
            return;
        }
        self.try_steer_next(thread_index);
        let thread = &self.threads[thread_index];
        if !is_sending_any(thread) && !waiting_live(&thread.follow_ups, &thread.live_inbox).is_empty() {
            self.soft_stop(thread_index);
        }
    }

    /// Ends the running turn without a "stopped by you" note. Not before the agent has answered: the prompt
    /// might not have reached it yet. A routed turn finishes first, since its reply is the next phase's input.
    fn soft_stop(&mut self, thread_index: usize) {
        let thread = &mut self.threads[thread_index];
        if thread.state != ThreadState::Running || thread.steering || thread.queued_prompt.is_some() || !thread.turn_has_output() || self.routes.contains_key(&thread.id) {
            return;
        }
        let Some(stop) = self.stop_signals.get(&thread.id) else { return };
        thread.steering = true;
        stop.notify_one();
    }

    pub(super) fn has_live_to_send(&self, thread_index: usize) -> bool {
        let thread = &self.threads[thread_index];
        is_sending_any(thread) || !waiting_live(&thread.follow_ups, &thread.live_inbox).is_empty()
    }

    /// Sends the live messages as the next turn, shown as you wrote them. False when there are none.
    pub(super) fn send_live_now(&mut self, thread_index: usize) -> bool {
        let thread = &mut self.threads[thread_index];
        drop_delivered(thread);
        if is_sending_any(thread) {
            self.after_steer.insert(thread.id.clone(), AfterSteer::LiveOnly);
            return true;
        }
        let items = waiting_live(&thread.follow_ups, &thread.live_inbox);
        if items.is_empty() {
            return false;
        }
        for item in &items {
            remove_first(&mut thread.follow_ups, &item.text);
        }
        thread.live_inbox.clear();
        offer_inbox(thread);
        let shown = items.iter().map(|item| item.text.as_str()).collect::<Vec<_>>().join("\n\n");
        self.submit(thread_index, soft_stop_prompt(&items, &shown));
        crate::compact::relabel_last_user_message(&mut self.threads[thread_index], &shown);
        true
    }

    fn finish_after_steer(&mut self, thread_index: usize) {
        let thread = &self.threads[thread_index];
        if is_sending_any(thread) {
            return;
        }
        let busy = thread.is_busy();
        let Some(after) = self.after_steer.remove(&thread.id) else { return };
        if busy {
            return;
        }
        if matches!(after, AfterSteer::LiveOnly) && self.send_live_now(thread_index) {
            return;
        }
        self.send_follow_ups(thread_index);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(text: &str, state: SteerState) -> LiveItem {
        LiveItem { steer: state, ..LiveItem::new(text, false) }
    }

    fn texts(items: &[LiveItem]) -> Vec<&str> {
        items.iter().map(|item| item.text.as_str()).collect()
    }

    /// A thread with one message in flight. The empty pool keeps anything from being spawned.
    fn hub_with_message_in_flight() -> Hub {
        let (pool_events, _pool_events_reader) = tokio::sync::mpsc::unbounded_channel();
        let pool = agent::pool::Pool::new(Vec::new(), pool_events);
        let (messages, _messages_reader) = tokio::sync::mpsc::unbounded_channel();
        let mut hub = Hub::new(pool, messages, String::new());
        let mut thread = Thread::new(0, String::new());
        thread.id = "steer-test".into();
        thread.start_turn("build it");
        thread.follow_ups = vec!["also test".into()];
        thread.live_inbox = vec![item("also test", SteerState::Sending)];
        hub.threads.push(thread);
        hub
    }

    fn user_messages(hub: &Hub) -> usize {
        hub.threads[0].items.iter().filter(|item| matches!(item, ChatItem::User(_))).count()
    }

    #[::core::prelude::v1::test]
    fn only_finished_tool_steps_count() {
        assert!(completes_a_tool(&json!({ "sessionUpdate": "tool_call_update", "status": "completed" })));
        assert!(!completes_a_tool(&json!({ "sessionUpdate": "tool_call", "status": "in_progress" })));
        assert!(!completes_a_tool(&json!({ "sessionUpdate": "plan", "status": "completed" })));
    }

    #[::core::prelude::v1::test]
    fn only_queued_messages_that_are_not_in_flight_wait_to_be_sent() {
        let follow_ups = vec!["a".to_string(), "b".to_string()];
        let live = [item("a", SteerState::Sending), item("b", SteerState::Refused), item("decision", SteerState::Untried)];
        assert_eq!(texts(&waiting_live(&follow_ups, &live)), ["b"]);
    }

    #[::core::prelude::v1::test]
    fn a_refused_message_holds_back_the_later_ones() {
        let follow_ups = vec!["a".to_string(), "b".to_string()];
        assert_eq!(next_to_steer(&follow_ups, &[item("a", SteerState::Refused), item("b", SteerState::Untried)]), None);
        assert_eq!(next_to_steer(&follow_ups, &[item("note", SteerState::Untried), item("b", SteerState::Untried)]), Some(1));
    }

    #[::core::prelude::v1::test]
    fn the_prompt_names_who_wrote() {
        assert!(soft_stop_prompt(&[LiveItem::new("x", false)], "x").starts_with(USER_HEADER));
        assert!(soft_stop_prompt(&[LiveItem::new("x", true)], "x").starts_with(TEAM_HEADER));
    }

    #[::core::prelude::v1::test]
    fn a_reply_after_the_turn_ended_adds_the_message_once() {
        let mut hub = hub_with_message_in_flight();
        let generation = hub.threads[0].turn_generation;
        hub.threads[0].finish_turn(None);
        hub.settle_live_inbox(0, true);
        hub.send_follow_ups(0);
        assert_eq!(hub.threads[0].follow_ups, ["also test"], "held back while in flight");
        hub.on_steered("steer-test", generation, "also test".into());
        hub.on_steered("steer-test", generation, "also test".into());
        assert_eq!(user_messages(&hub), 2);
        assert!(hub.threads[0].follow_ups.is_empty() && hub.threads[0].live_inbox.is_empty());
        assert_eq!(hub.threads[0].turns, 1);
    }

    #[::core::prelude::v1::test]
    fn a_failed_steer_keeps_the_message_queued() {
        let mut hub = hub_with_message_in_flight();
        let generation = hub.threads[0].turn_generation;
        hub.on_steer_failed("steer-test", generation, "also test".into());
        assert_eq!(hub.threads[0].follow_ups, ["also test"]);
        assert_eq!(hub.threads[0].live_inbox[0].steer, SteerState::Refused);
        assert_eq!(user_messages(&hub), 1);
    }
}
