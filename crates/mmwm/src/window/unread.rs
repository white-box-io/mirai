//! Unread threads, the main window's rule: a thread is unread when it finished a turn since you last had it
//! open, and is not running now. Threads seen for the first time count as read. The sidebar row and the tab
//! of an unread thread show its title in bold with a small dot. The hub plays the finish and question sounds.

use std::collections::{HashMap, HashSet};

use agent::thread::ThreadState;
use hub::Hub;

use super::MmwmWindow;

/// The seen turn count after this look, and whether the thread is unread.
pub(crate) fn look_at(turns: usize, seen: Option<usize>, running: bool, shown: bool) -> (usize, bool) {
    let seen = match seen {
        Some(seen) if !shown => seen,
        _ => turns,
    };
    (seen, turns > seen && !running)
}

pub(crate) fn unread_threads(hub: &Hub, seen_turns: &mut HashMap<String, usize>, shown: Option<&str>) -> HashSet<String> {
    let mut unread = HashSet::new();
    for thread in &hub.threads {
        let running = thread.state == ThreadState::Running || thread.queued_prompt.is_some();
        let (seen, is_unread) = look_at(thread.turns, seen_turns.get(&thread.id).copied(), running, shown == Some(thread.id.as_str()));
        seen_turns.insert(thread.id.clone(), seen);
        if is_unread {
            unread.insert(thread.id.clone());
        }
    }
    if seen_turns.len() > hub.threads.len() {
        let live: HashSet<&str> = hub.threads.iter().map(|thread| thread.id.as_str()).collect();
        seen_turns.retain(|id, _| live.contains(id.as_str()));
    }
    unread
}

impl MmwmWindow {
    /// Locks the hub: with the hub already locked, call `unread_threads` instead.
    pub(crate) fn refresh_unread(&mut self) {
        let shown = self.page().thread_id().map(String::from);
        let hub = self.hub.read();
        self.unread = unread_threads(&hub, &mut self.seen_turns, shown.as_deref());
    }

    pub(crate) fn is_unread(&self, thread_id: &str) -> bool {
        self.unread.contains(thread_id)
    }
}

#[cfg(test)]
mod tests {
    use super::look_at;

    #[::core::prelude::v1::test]
    fn a_finished_turn_you_did_not_see_is_unread() {
        assert_eq!(look_at(3, None, false, false), (3, false), "first seen counts as read");
        assert_eq!(look_at(4, Some(3), false, false), (3, true), "a new turn while away");
        assert_eq!(look_at(4, Some(3), true, false), (3, false), "not while it runs");
        assert_eq!(look_at(4, Some(3), false, true), (4, false), "open marks it read");
    }
}
