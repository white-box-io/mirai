//! What the shared message box remembers per thread: the unsent draft, and the last prompts sent
//! (Up and Down in an empty box walk through them). Kept in memory only.

use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;

const HISTORY_LIMIT: usize = 50;
/// Key used while no thread is open (the "new thread" page).
const NO_THREAD_KEY: &str = "";

#[derive(Default)]
struct ComposerMemory {
    owner: Option<String>,
    drafts: HashMap<String, String>,
    history: HashMap<String, VecDeque<String>>,
    /// Position in the open thread's history while walking it, newest = last.
    history_position: Option<usize>,
    /// The text that was typed before the walk began, put back when walking forward past the newest.
    stashed_text: String,
    /// The text the last Up or Down put in the box; any other text ends the walk.
    recalled_text: Option<String>,
}

static MEMORY: Mutex<Option<ComposerMemory>> = Mutex::new(None);

fn with_memory<T>(action: impl FnOnce(&mut ComposerMemory) -> T) -> T {
    let mut guard = MEMORY.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    action(guard.get_or_insert_with(ComposerMemory::default))
}

pub(crate) fn thread_key(thread_id: Option<&str>) -> String {
    thread_id.unwrap_or(NO_THREAD_KEY).to_string()
}

/// Call every frame with the open thread. When the thread changed, the box text is saved for the old one
/// and the draft to show for the new one is returned.
pub(crate) fn switch_to(key: &str, current_text: &str) -> Option<String> {
    with_memory(|memory| memory.switch_to(key, current_text))
}

pub(crate) fn remember_sent(key: &str, text: &str) {
    with_memory(|memory| memory.remember_sent(key, text));
}

/// Up: the previous sent prompt, when the box is empty or still shows a recalled prompt.
pub(crate) fn recall_older(key: &str, current_text: &str) -> Option<String> {
    with_memory(|memory| memory.recall(key, current_text, Direction::Older))
}

/// Down: the next prompt, or the text typed before the walk began.
pub(crate) fn recall_newer(key: &str, current_text: &str) -> Option<String> {
    with_memory(|memory| memory.recall(key, current_text, Direction::Newer))
}

#[derive(Clone, Copy, PartialEq)]
enum Direction {
    Older,
    Newer,
}

impl ComposerMemory {
    fn switch_to(&mut self, key: &str, current_text: &str) -> Option<String> {
        let Some(owner) = self.owner.clone() else {
            self.owner = Some(key.to_string());
            return None;
        };
        if owner == key {
            return None;
        }
        if current_text.trim().is_empty() {
            self.drafts.remove(&owner);
        } else {
            self.drafts.insert(owner, current_text.to_string());
        }
        self.owner = Some(key.to_string());
        self.end_walk();
        Some(self.drafts.get(key).cloned().unwrap_or_default())
    }

    fn remember_sent(&mut self, key: &str, text: &str) {
        let text = text.trim();
        self.end_walk();
        if text.is_empty() {
            return;
        }
        let history = self.history.entry(key.to_string()).or_default();
        if history.back().map(String::as_str) == Some(text) {
            return;
        }
        history.push_back(text.to_string());
        while history.len() > HISTORY_LIMIT {
            history.pop_front();
        }
    }

    fn end_walk(&mut self) {
        self.history_position = None;
        self.recalled_text = None;
        self.stashed_text.clear();
    }

    fn walking(&self, current_text: &str) -> bool {
        self.history_position.is_some() && self.recalled_text.as_deref() == Some(current_text)
    }

    fn recall(&mut self, key: &str, current_text: &str, direction: Direction) -> Option<String> {
        let walking = self.walking(current_text);
        if !walking {
            self.end_walk();
            if direction == Direction::Newer || !current_text.is_empty() {
                return None;
            }
        }
        let length = self.history.get(key).map_or(0, VecDeque::len);
        if length == 0 {
            return None;
        }
        let next_position = match (self.history_position, direction) {
            (None, _) => {
                self.stashed_text = current_text.to_string();
                Some(length - 1)
            }
            (Some(position), Direction::Older) => Some(position.saturating_sub(1)),
            (Some(position), Direction::Newer) if position + 1 < length => Some(position + 1),
            (Some(_), Direction::Newer) => None,
        };
        let text = match next_position {
            Some(position) => self.history.get(key).and_then(|history| history.get(position)).cloned().unwrap_or_default(),
            None => std::mem::take(&mut self.stashed_text),
        };
        self.history_position = next_position;
        self.recalled_text = next_position.map(|_| text.clone());
        Some(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn drafts_follow_the_thread() {
        let mut memory = ComposerMemory::default();
        assert_eq!(memory.switch_to("a", ""), None);
        assert_eq!(memory.switch_to("b", "half typed"), Some(String::new()));
        assert_eq!(memory.switch_to("a", "other"), Some("half typed".to_string()));
        assert_eq!(memory.switch_to("b", ""), Some("other".to_string()));
    }

    #[::core::prelude::v1::test]
    fn history_walks_back_and_forward() {
        let mut memory = ComposerMemory::default();
        memory.remember_sent("a", "one");
        memory.remember_sent("a", "two");
        assert_eq!(memory.recall("a", "", Direction::Older), Some("two".to_string()));
        assert_eq!(memory.recall("a", "two", Direction::Older), Some("one".to_string()));
        assert_eq!(memory.recall("a", "one", Direction::Newer), Some("two".to_string()));
        assert_eq!(memory.recall("a", "two", Direction::Newer), Some(String::new()));
        assert_eq!(memory.recall("a", "typed", Direction::Older), None);
    }

    #[::core::prelude::v1::test]
    fn history_keeps_fifty_and_skips_repeats() {
        let mut memory = ComposerMemory::default();
        for number in 0..60 {
            memory.remember_sent("a", &format!("prompt {number}"));
        }
        memory.remember_sent("a", "prompt 59");
        assert_eq!(memory.history["a"].len(), HISTORY_LIMIT);
        assert_eq!(memory.history["a"].front().map(String::as_str), Some("prompt 10"));
    }
}
