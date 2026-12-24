//! Messages that joined a running turn, and the waiting ones. A steered message is a user item inside a turn,
//! so whatever looks for "the message that started the turn" must skip it.

use super::*;

/// The indexes as they are after the items at `removed` (ascending) are gone.
fn indexes_after_removal<'a>(indexes: impl Iterator<Item = &'a usize>, removed: &[usize]) -> Vec<(usize, usize)> {
    indexes
        .filter(|index| removed.binary_search(index).is_err())
        .map(|&index| (index, index - removed.partition_point(|&gone| gone < index)))
        .collect()
}

impl Thread {
    /// True when the message at `index` of `follow_ups` waits for the end of the turn.
    /// Of equal texts, the first ones are the live ones.
    pub fn waits_for_end(&self, index: usize) -> bool {
        let Some(text) = self.follow_ups.get(index) else { return false };
        let earlier_equal = self.follow_ups[..index].iter().filter(|waiting| *waiting == text).count();
        let live_equal = self.live_inbox.iter().filter(|item| &item.text == text).count();
        earlier_equal >= live_equal
    }

    /// The message that started the newest turn.
    pub fn turn_prompt_index(&self) -> Option<usize> {
        (0..self.items.len()).rev().find(|index| matches!(self.items[*index], ChatItem::User(_)) && !self.steered.contains(index))
    }

    /// The running turn has replied or used a tool, so its prompt did reach the agent.
    pub fn turn_has_output(&self) -> bool {
        let turn_items = self.items.get(self.turn_first_item..).unwrap_or_default();
        turn_items.iter().any(|item| matches!(item, ChatItem::Agent(_) | ChatItem::Thought(_) | ChatItem::Tool { .. }))
    }

    pub fn push_steered(&mut self, text: String) {
        let index = self.items.len();
        self.steered.insert(index);
        self.sent_at.insert(index, unix_seconds(std::time::SystemTime::now()));
        self.items.push(ChatItem::User(text));
        self.last_activity = Instant::now();
    }

    /// Removes the items from `start` on that are `unwanted`; steered marks and send times follow their items.
    pub fn remove_items_from(&mut self, start: usize, unwanted: impl Fn(&ChatItem) -> bool) {
        let removed: Vec<usize> = (start..self.items.len()).filter(|&index| unwanted(&self.items[index])).collect();
        self.steered = indexes_after_removal(self.steered.iter(), &removed).into_iter().map(|(_, new_index)| new_index).collect();
        self.sent_at = indexes_after_removal(self.sent_at.keys(), &removed).into_iter().map(|(old_index, new_index)| (new_index, self.sent_at[&old_index])).collect();
        let mut index = 0;
        self.items.retain(|_| {
            let keep = removed.binary_search(&index).is_err();
            index += 1;
            keep
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn indexes_move_up_past_removed_items() {
        let indexes = [1usize, 3, 5];
        assert_eq!(indexes_after_removal(indexes.iter(), &[2, 3]), [(1, 1), (5, 3)]);
    }

    #[::core::prelude::v1::test]
    fn only_messages_outside_the_live_inbox_wait_for_the_end() {
        let mut thread = Thread::new(0, String::new());
        thread.follow_ups = vec!["a".into(), "b".into(), "a".into()];
        thread.live_inbox = vec![LiveItem::new("a", false)];
        assert_eq!([thread.waits_for_end(0), thread.waits_for_end(1), thread.waits_for_end(2), thread.waits_for_end(3)], [false, true, true, false]);
    }

    #[::core::prelude::v1::test]
    fn a_steered_message_is_not_the_turn_prompt_and_is_saved() {
        let mut thread = Thread::new(0, String::new());
        thread.start_turn("build it");
        thread.push_steered("also test".into());
        assert_eq!(thread.turn_prompt_index(), Some(0));
        let restored = Thread::from_saved(thread.to_saved("a"), 0);
        assert!(restored.steered.contains(&1));
    }

    #[::core::prelude::v1::test]
    fn removing_items_keeps_the_marks_on_their_messages() {
        let mut thread = Thread::new(0, String::new());
        thread.start_turn("plan");
        thread.items.push(ChatItem::Agent("draft".into()));
        thread.push_steered("more".into());
        thread.remove_items_from(1, |item| matches!(item, ChatItem::Agent(_)));
        assert_eq!(thread.steered.iter().copied().collect::<Vec<_>>(), [1]);
        assert!(thread.sent_at.contains_key(&1) && !thread.sent_at.contains_key(&2));
    }
}
