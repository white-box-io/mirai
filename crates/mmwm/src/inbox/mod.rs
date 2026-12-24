//! Needs you: what waits on you across all projects, a list on the left and the picked one on the right. Up and
//! Down move, 1–9 answer, Enter opens the thread. An item can be put off for an hour.

mod detail;
mod list;

use std::time::Duration;

use agent::quota::now_seconds;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;
use hub::HubCall;

use crate::MmwmWindow;
use crate::data::needs_you::{NeedItem, NeedKind};
use crate::kit::{Sound, play};
use crate::window::regions::Region;

const SNOOZE_SECONDS: u64 = 60 * 60;

pub struct InboxState {
    pub reply: Entity<InputState>,
    /// The picked item's key; the first one when it is gone.
    pub picked: Option<String>,
    _subscription: Subscription,
}

impl InboxState {
    pub fn new(window: &mut Window, cx: &mut Context<MmwmWindow>) -> Self {
        let reply = cx.new(|cx| InputState::new(window, cx).placeholder("Or say what you want instead"));
        let subscription = cx.subscribe_in(&reply, window, |this, _, event: &InputEvent, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.send_reply(window, cx);
            }
        });
        Self { reply, picked: None, _subscription: subscription }
    }
}

/// The place after `current` in a list of `count`, stopping at its ends.
fn stepped(current: usize, count: usize, down: bool) -> usize {
    if down { (current + 1).min(count.saturating_sub(1)) } else { current.saturating_sub(1) }
}

impl MmwmWindow {
    /// What waits on you, without what you put off.
    pub(crate) fn waiting_items(&self) -> Vec<NeedItem> {
        let now = now_seconds();
        self.snapshot.needs_you.iter().filter(|item| self.snoozed.get(&item.key()).is_none_or(|until| *until <= now)).cloned().collect()
    }

    fn picked_index(&self, items: &[NeedItem]) -> usize {
        items.iter().position(|item| Some(item.key()) == self.inbox.picked).unwrap_or(0)
    }

    fn picked_need(&self) -> Option<NeedItem> {
        let items = self.waiting_items();
        items.get(self.picked_index(&items)).cloned()
    }

    fn pick_need(&mut self, key: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.inbox.picked.as_ref() != Some(&key) {
            self.inbox.reply.update(cx, |reply, cx| reply.set_value("", window, cx));
        }
        self.inbox.picked = Some(key);
        self.redraw(Region::Page, cx);
    }

    pub(crate) fn answer_picked(&mut self, index: usize, _: &mut Context<Self>) -> bool {
        let Some(item) = self.picked_need() else { return false };
        let Some(answer) = item.answers().into_iter().nth(index) else { return false };
        self.give_answer(&item.thread_id, answer.choice);
        true
    }

    pub(crate) fn move_picked_need(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let items = self.waiting_items();
        if items.is_empty() {
            return false;
        }
        let current = self.picked_index(&items);
        match key {
            "up" | "down" => self.pick_need(items[stepped(current, items.len(), key == "down")].key(), window, cx),
            "enter" => self.open_thread(items[current].thread_id.clone(), window, cx),
            _ => return false,
        }
        true
    }

    /// Puts the item off for an hour; it comes back by itself.
    fn snooze(&mut self, key: String, cx: &mut Context<Self>) {
        play(Sound::Removed);
        let now = now_seconds();
        self.snoozed.retain(|_, until| *until > now);
        self.snoozed.insert(key, now + SNOOZE_SECONDS);
        self.save_layout(cx);
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(SNOOZE_SECONDS + 1)).await;
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }

    /// Your words go to the thread; for a review they send the work back.
    fn send_reply(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let words = self.inbox.reply.read(cx).value().trim().to_string();
        let Some(item) = self.picked_need().filter(|_| !words.is_empty()) else { return };
        if matches!(item.kind, NeedKind::Review { .. }) {
            self.send_back(item.thread_id, words);
        } else {
            play(Sound::Sent);
            self.hub.send(HubCall::SendMessage { thread_id: item.thread_id, prompt: words });
        }
        self.inbox.reply.update(cx, |reply, cx| reply.set_value("", window, cx));
    }
}

#[cfg(test)]
mod tests {
    use super::stepped;

    #[::core::prelude::v1::test]
    fn the_pick_stops_at_both_ends() {
        assert_eq!(stepped(0, 3, false), 0);
        assert_eq!(stepped(1, 3, true), 2);
        assert_eq!(stepped(2, 3, true), 2);
    }
}
