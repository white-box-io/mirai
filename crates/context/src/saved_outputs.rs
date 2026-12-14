//! The untrimmed text of trimmed results, kept in memory so an agent can ask for it with `full_output`.

use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard};

pub const SAVED_OUTPUTS_KEPT: usize = 20;

/// The untrimmed text of the last trimmed results, by id.
pub struct SavedOutputs {
    next_number: u64,
    entries: VecDeque<(String, String)>,
}

impl SavedOutputs {
    pub const fn new() -> SavedOutputs {
        SavedOutputs { next_number: 0, entries: VecDeque::new() }
    }

    pub fn save(&mut self, text: String) -> String {
        self.next_number += 1;
        let id = format!("out{}", self.next_number);
        self.entries.push_back((id.clone(), text));
        while self.entries.len() > SAVED_OUTPUTS_KEPT {
            self.entries.pop_front();
        }
        id
    }

    pub fn get(&self, id: &str) -> Option<&str> {
        self.entries.iter().find(|(saved_id, _)| saved_id == id).map(|(_, text)| text.as_str())
    }
}

impl Default for SavedOutputs {
    fn default() -> Self {
        Self::new()
    }
}

static SAVED: Mutex<SavedOutputs> = Mutex::new(SavedOutputs::new());

/// The store shared by every tool and by the checks that run after a turn.
pub fn saved_outputs() -> MutexGuard<'static, SavedOutputs> {
    SAVED.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Text cut down to `max_tokens`. A cut text ends with the line that tells the agent how to get all of it.
pub fn trim_and_save(text: &str, max_tokens: usize, store: &mut SavedOutputs) -> String {
    let trimmed = crate::trim(text, max_tokens);
    if trimmed.trim_end() == crate::output_trim::strip_ansi(text).trim_end() {
        return trimmed;
    }
    let cut_lines = text.lines().count().saturating_sub(trimmed.lines().count());
    let id = store.save(text.to_string());
    format!("{trimmed}\n[trimmed {cut_lines} lines — call full_output with id {id} for all]")
}

/// Command output made shorter by the `compress` filters, ending with the line that names the saved
/// original. None when no filter helped (nothing is saved then). The caller checks the setting.
pub fn shorten_and_save(command: &str, text: &str, exit_code: Option<i32>, store: &mut SavedOutputs) -> Option<String> {
    let shortened = compress::compress(command, text, exit_code);
    if shortened.saved_bytes == 0 {
        return None;
    }
    let id = store.save(text.to_string());
    Some(format!("{}\n[shortened by {} bytes — call full_output with id {id} for all]", shortened.text.trim_end(), shortened.saved_bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortened_output_keeps_the_original_for_full_output() {
        let text = "polling server...\n".repeat(300);
        let mut store = SavedOutputs::new();
        let shortened = shorten_and_save("./custom-script.sh", &text, Some(0), &mut store).unwrap();
        assert!(shortened.starts_with("polling server...  (x300)"));
        assert!(shortened.ends_with("call full_output with id out1 for all]"));
        assert_eq!(store.get("out1"), Some(text.as_str()));
    }

    #[test]
    fn small_output_is_not_shortened_or_saved() {
        let mut store = SavedOutputs::new();
        assert_eq!(shorten_and_save("git status", "clean\n", Some(0), &mut store), None);
        assert_eq!(store.get("out1"), None);
    }

    #[test]
    fn saved_outputs_keep_only_the_latest() {
        let mut store = SavedOutputs::new();
        for number in 0..(SAVED_OUTPUTS_KEPT + 2) {
            store.save(number.to_string());
        }
        assert_eq!(store.get("out1"), None);
        assert_eq!(store.get("out22"), Some("21"));
    }

    #[test]
    fn short_text_is_not_saved() {
        let mut store = SavedOutputs::new();
        assert_eq!(trim_and_save("one line", 500, &mut store), "one line");
        assert_eq!(store.get("out1"), None);
    }

    #[test]
    fn long_text_is_cut_and_saved_in_full() {
        let text: String = (0..3000).map(|number| format!("line {number} of the build log\n")).collect();
        let mut store = SavedOutputs::new();
        let trimmed = trim_and_save(&text, 300, &mut store);
        assert!(trimmed.ends_with("call full_output with id out1 for all]"));
        assert_eq!(store.get("out1"), Some(text.as_str()));
    }
}
