//! Answer cache wiring: a thread's first message, when it only reads, may be answered from the saved answer.
//! The pure rules live in `context::answer_cache`; this file decides when to ask and when to save.

use agent::thread::{ChatItem, Thread};
use context::answer_cache::{self, CachedAnswer};
use serde_json::{Value, json};
use std::path::Path;

use crate::Hub;

fn now_seconds() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_secs())
}

/// Only a thread's first plain message: a later one depends on the conversation, which the key does not cover.
fn is_eligible(thread: &Thread, prompt: &str) -> bool {
    let has_earlier_message = thread.items.iter().any(|item| matches!(item, ChatItem::User(_)));
    !prompt.trim_start().starts_with('/') &&thread.parent_thread_id.is_none() && !has_earlier_message
}

fn key_for(thread: &Thread, provider: &str, prompt: &str) -> Option<String> {
    let mut contents = Vec::new();
    for attachment in agent::attachments::find_in(prompt, &thread.cwd) {
        let bytes = std::fs::read(&attachment.path).ok()?;
        contents.push((attachment.path.to_string_lossy().into_owned(), bytes));
    }
    let model = format!("{provider}/{}", thread.wanted_model.clone().or_else(|| thread.model.clone()).unwrap_or_default());
    Some(answer_cache::answer_key(prompt, &model, &contents))
}

/// Paths of every file the reply read. None when a read has no path in its title (it cannot be checked later).
fn read_paths(reply: &[ChatItem]) -> Option<Vec<String>> {
    let mut paths = Vec::new();
    for item in reply {
        if let ChatItem::Tool { kind, title, .. } = item {
            if kind == "read" {
                paths.push(answer_cache::read_path_from_title(title)?.to_string());
            }
        }
    }
    Some(paths)
}

fn tool_kinds(reply: &[ChatItem]) -> Vec<&str> {
    reply
        .iter()
        .filter_map(|item| match item {
            ChatItem::Tool { kind, .. } => Some(kind.as_str()),
            _ => None,
        })
        .collect()
}

fn answer_text(reply: &[ChatItem]) -> String {
    let parts: Vec<&str> = reply
        .iter()
        .filter_map(|item| match item {
            ChatItem::Agent(text) => Some(text.as_str()),
            _ => None,
        })
        .collect();
    parts.join("\n").trim().to_string()
}

impl Hub {
    /// With the cache on, a first read-only question seen before gets its saved answer and returns true.
    /// A miss remembers the key, so the answer is saved when the turn ends well.
    pub(crate) fn serve_cached_answer(&mut self, thread_index: usize, prompt: &str) -> bool {
        if !agent::context_prefs::answer_cache_enabled() {
            return false;
        }
        let thread = &self.threads[thread_index];
        if !is_eligible(thread, prompt) {
            return false;
        }
        let provider = self.pool.agent(thread.agent_index).spec.provider.clone();
        let Some(key) = key_for(thread, &provider, prompt) else { return false };
        let thread_id = thread.id.clone();
        let cwd = thread.cwd.clone();
        let skip_lookup = self.skip_cache_once.remove(&thread_id);
        let cached = answer_cache::lookup(&key).filter(|entry| !skip_lookup && answer_cache::stamps_unchanged(Path::new(&cwd), &entry.read_files));
        let Some(entry) = cached else {
            self.pending_answer_keys.insert(thread_id, key);
            return false;
        };
        let thread = &mut self.threads[thread_index];
        thread.start_turn(prompt);
        thread.items.push(ChatItem::Cached { text: entry.answer, saved_at: entry.saved_at });
        thread.finish_turn(None);
        self.save();
        true
    }

    /// Called when a turn ended well: saves the answer if the turn only read.
    pub(crate) fn remember_answer(&mut self, thread_index: usize) {
        let thread = &self.threads[thread_index];
        let Some(key) = self.pending_answer_keys.remove(&thread.id) else { return };
        let Some(user_index) = thread.items.iter().rposition(|item| matches!(item, ChatItem::User(_))) else { return };
        let reply = &thread.items[user_index + 1..];
        let changed_files = !thread.changes.is_empty() || !thread.files_touched.is_empty();
        if !answer_cache::is_cacheable(&tool_kinds(reply), changed_files) {
            return;
        }
        let answer = answer_text(reply);
        let Some(read_files) = read_paths(reply).and_then(|paths| answer_cache::stamp_files(Path::new(&thread.cwd), &paths)) else { return };
        if answer.is_empty() {
            return;
        }
        answer_cache::store(CachedAnswer { key, answer, saved_at: now_seconds(), read_files });
    }

    /// "Run again" under a cached answer: the message goes to the agent as usual, and the new answer replaces the saved one.
    pub(crate) fn run_again(&mut self, thread_id: &str) -> Value {
        let Some(thread_index) = self.thread_index_of(thread_id) else { return json!({ "error": "no such thread" }) };
        let thread = &mut self.threads[thread_index];
        let length = thread.items.len();
        let prompt = match (length.checked_sub(2).map(|index| &thread.items[index]), thread.items.last()) {
            (Some(ChatItem::User(prompt)), Some(ChatItem::Cached { .. })) if !thread.is_busy() => prompt.clone(),
            _ => return json!({ "error": "no cached answer to run again" }),
        };
        thread.items.truncate(length - 2);
        thread.sent_at.remove(&(length - 2));
        self.skip_cache_once.insert(thread_id.to_string());
        self.submit(thread_index, prompt);
        json!({ "threadId": thread_id, "sent": true })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool(kind: &str, title: &str) -> ChatItem {
        ChatItem::Tool { id: title.into(), title: title.into(), kind: kind.into(), status: "completed".into(), details: Default::default() }
    }

    #[test]
    fn only_a_first_plain_message_is_eligible() {
        let mut thread = Thread::new(0, "C:\\work".into());
        assert!(is_eligible(&thread, "what does this do"));
        assert!(!is_eligible(&thread, "/compact"));
        thread.items.push(ChatItem::User("earlier".into()));
        assert!(!is_eligible(&thread, "and then?"));
    }

    #[test]
    fn read_paths_need_a_path_in_every_read_title() {
        let reply = vec![tool("read", "Read src/a.rs"), tool("think", "Thinking"), tool("read", "Read src/b.rs")];
        assert_eq!(read_paths(&reply), Some(vec!["src/a.rs".to_string(), "src/b.rs".to_string()]));
        assert_eq!(read_paths(&[tool("read", "Read File")]), None);
    }

    #[test]
    fn answer_is_the_agent_text_of_the_reply() {
        let reply = vec![ChatItem::Thought("hmm".into()), ChatItem::Agent("First.".into()), tool("read", "Read a.rs"), ChatItem::Agent("Second.".into())];
        assert_eq!(answer_text(&reply), "First.\nSecond.");
        assert_eq!(tool_kinds(&reply), vec!["read"]);
    }
}
