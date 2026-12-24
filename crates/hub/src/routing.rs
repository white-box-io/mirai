//! Smart routing: a thread's first message goes to the cheapest free account when the task is small. A large
//! task is planned by the strong account, then built by the cheap one; the strong account may review the diff once.
//! The pure rules (size, account choice, prompts) come first; the hub wiring is at the end.

use agent::thread::ChatItem;
use serde_json::json;
use std::collections::HashSet;

use crate::{Hub, HubCall};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskSize {
    Small,
    Large,
}

const LARGE_WORDS: [&str; 9] = ["implement", "refactor", "feature", "migrate", "redesign", "rewrite", "architecture", "integrate", "overhaul"];
const LARGE_PHRASES: [&str; 5] = ["add support", "across the", "all files", "every file", "multiple files"];
const SMALL_WORDS: [&str; 6] = ["typo", "rename", "explain", "spelling", "comment", "docstring"];
const SMALL_PHRASES: [&str; 3] = ["what does", "what is", "why does"];
/// A prompt this long is a large task unless it only asks for an explanation.
const LONG_PROMPT_WORDS: usize = 80;
const EXPLAIN_MAX_WORDS: usize = 400;

fn words_of(text: &str) -> Vec<String> {
    text.split(|character: char| !character.is_alphanumeric()).filter(|word| !word.is_empty()).map(str::to_lowercase).collect()
}

/// The token without quotes and punctuation (lowercase) when it looks like a file name with an extension.
fn file_name_in(token: &str) -> Option<String> {
    let token = token.trim_matches(|character: char| matches!(character, '"' | '\'' | '`' | '(' | ')' | '[' | ']' | ',' | ';' | ':' | '@' | '.'));
    if token.starts_with("http") {
        return None;
    }
    let (base, extension) = token.rsplit_once('.')?;
    let extension_ok = (2..=5).contains(&extension.len()) && extension.chars().all(|character| character.is_ascii_alphanumeric()) && extension.chars().any(|character| character.is_ascii_alphabetic());
    (extension_ok && base.chars().any(|character| character.is_alphabetic())).then(|| token.to_lowercase())
}

/// How many different files the prompt names (by file name with an extension).
pub fn files_mentioned(prompt: &str) -> usize {
    prompt.split_whitespace().filter_map(file_name_in).collect::<HashSet<_>>().len()
}

/// Small: short, at most one file, or just a question or a typo. Large: several files, "implement / refactor /
/// feature" words, or a long prompt. Anything unclear is small.
pub fn classify_task(prompt: &str) -> TaskSize {
    let lower = prompt.to_lowercase();
    let words = words_of(&lower);
    let has_large_word = words.iter().any(|word| LARGE_WORDS.iter().any(|large| word.starts_with(large))) || LARGE_PHRASES.iter().any(|phrase| lower.contains(phrase));
    if has_large_word || files_mentioned(prompt) >= 2 {
        return TaskSize::Large;
    }
    let has_small_word = words.iter().any(|word| SMALL_WORDS.contains(&word.as_str())) || SMALL_PHRASES.iter().any(|phrase| lower.contains(phrase));
    if has_small_word && words.len() <= EXPLAIN_MAX_WORDS {
        return TaskSize::Small;
    }
    if words.len() > LONG_PROMPT_WORDS { TaskSize::Large } else { TaskSize::Small }
}

/// What routing needs to know about one account.
#[derive(Debug, Clone)]
pub struct Candidate {
    pub index: usize,
    pub provider: String,
    /// At its limit, nearly out of quota, or hidden: never chosen.
    pub limited: bool,
    /// Already has a running thread.
    pub busy: bool,
    /// Kept warm (or holds the spare session): answers without a start-up wait.
    pub warm: bool,
    /// Quota used in 10% steps, 0 when the provider does not say.
    pub quota_step: u32,
}

fn cost_rank(order: &[String], provider: &str) -> usize {
    order.iter().position(|known| known.eq_ignore_ascii_case(provider)).unwrap_or(order.len())
}

/// The cheapest account that can take work: provider kind by the cost order, then idle before busy, warm before cold,
/// then the most quota left.
pub fn cheapest_account(candidates: &[Candidate], cost_order: &[String]) -> Option<usize> {
    candidates.iter().filter(|candidate| !candidate.limited).min_by_key(|candidate| (cost_rank(cost_order, &candidate.provider), candidate.busy, !candidate.warm, candidate.quota_step)).map(|candidate| candidate.index)
}

pub fn plan_request(prompt: &str) -> String {
    format!("{prompt}\n\nWrite a step plan only; do not edit files.")
}

pub fn build_request(task: &str, plan: &str) -> String {
    format!("Build this task by following the plan below. Do what the plan says, then reply with a short summary of what you changed.\n\nTask:\n{task}\n\nPlan:\n{plan}")
}

/// Where a routed large task stands.
pub(crate) enum RoutePhase {
    /// The strong account is writing the plan; the cheap account builds it after.
    Planning { task: String, builder_id: String },
    /// The cheap account is building; the strong one reviews the diff after, when `reviewer_id` is set.
    Building { reviewer_id: Option<String> },
}

impl Hub {
    pub(crate) fn routing_candidates(&self) -> Vec<Candidate> {
        let busy: Vec<usize> = self.threads.iter().filter(|thread| thread.state == agent::thread::ThreadState::Running).map(|thread| thread.agent_index).collect();
        (0..self.pool.agent_count())
            .filter(|&index| {
                let spec = &self.pool.agent(index).spec;
                !spec.terminal_only && spec.provider != "kaggle" && !crate::turns::is_antigravity(spec) && !self.pool.is_down(index)
            })
            .map(|index| Candidate {
                index,
                provider: self.pool.agent(index).spec.provider.clone(),
                limited: self.pool.is_limited(index) || self.nearly_out(index),
                busy: busy.contains(&index),
                warm: self.pool.is_warm(index),
                quota_step: self.quota_used(index).map(|used| (used / 10.0) as u32).unwrap_or(0),
            })
            .collect()
    }

    /// The strong account from Settings, when it can take work now.
    fn strong_account_index(&self) -> Option<usize> {
        let index = self.pool.index_of(&agent::routing_prefs::strong_account())?;
        (!self.pool.is_limited(index) && !self.pool.is_down(index) && !self.nearly_out(index)).then_some(index)
    }

    /// Moves the thread to `agent_index` (when it is on another account) and leaves one "Routed: ..." line in the chat.
    fn route_to(&mut self, thread_index: usize, agent_index: usize, text: String) {
        if self.threads[thread_index].agent_index != agent_index {
            self.move_thread_with_note(thread_index, agent_index, false);
        }
        self.threads[thread_index].items.push(ChatItem::Note(text));
    }

    fn agent_name_of(&self, agent_index: usize) -> String {
        self.pool.agent(agent_index).spec.display_name.clone()
    }

    /// Called before a thread's message is sent. On a thread's first message with routing on, picks the account
    /// (small) or starts the plan (large). Returns the text to send and whether it is the plan request.
    pub(crate) fn apply_routing(&mut self, thread_index: usize, prompt: String) -> (String, bool) {
        let thread = &self.threads[thread_index];
        let routing_on = thread.route_override.unwrap_or_else(agent::routing_prefs::smart_routing_enabled);
        let is_first_message = !thread.items.iter().any(|item| matches!(item, ChatItem::User(_)));
        let is_plain = !prompt.trim_start().starts_with('/') && thread.parent_thread_id.is_none() && thread.load_session_id.is_none();
        if !routing_on || !is_first_message || !is_plain {
            return (prompt, false);
        }
        let cost_order = agent::routing_prefs::cost_order();
        let Some(cheap_index) = cheapest_account(&self.routing_candidates(), &cost_order) else {
            let name = self.agent_name_of(thread.agent_index);
            self.threads[thread_index].items.push(ChatItem::Note(format!("Routed: no free account to choose from, staying on {name}")));
            return (prompt, false);
        };
        let cheap_name = self.agent_name_of(cheap_index);
        if classify_task(&prompt) == TaskSize::Small {
            self.route_to(thread_index, cheap_index, format!("Routed: small \u{2192} {cheap_name}"));
            return (prompt, false);
        }
        match self.strong_account_index().filter(|&strong_index| strong_index != cheap_index) {
            Some(strong_index) => {
                let strong_name = self.agent_name_of(strong_index);
                self.route_to(thread_index, strong_index, format!("Routed: large \u{2192} plan by {strong_name}, build by {cheap_name}"));
                let builder_id = self.pool.agent(cheap_index).spec.id.clone();
                let thread_id = self.threads[thread_index].id.clone();
                self.routes.insert(thread_id, RoutePhase::Planning { task: prompt.clone(), builder_id });
                (plan_request(&prompt), true)
            }
            None => {
                self.route_to(thread_index, cheap_index, format!("Routed: large \u{2192} {cheap_name} (no separate strong account set in Settings)"));
                (prompt, false)
            }
        }
    }

    /// A routed thread's turn ended: after the plan, hand it to the cheap account; after the build, ask the strong one to review.
    pub(crate) fn advance_route(&mut self, thread_index: usize, ok: bool) {
        let thread_id = self.threads[thread_index].id.clone();
        let Some(phase) = self.routes.remove(&thread_id) else { return };
        if !ok {
            self.threads[thread_index].items.push(ChatItem::Note("routing stopped: the turn failed".into()));
            return;
        }
        match phase {
            RoutePhase::Planning { task, builder_id } => self.build_from_plan(thread_index, task, builder_id),
            RoutePhase::Building { reviewer_id } => self.review_by_strong(thread_index, reviewer_id),
        }
    }

    fn build_from_plan(&mut self, thread_index: usize, task: String, builder_id: String) {
        let thread = &mut self.threads[thread_index];
        let Some(user_index) = thread.items.iter().rposition(|item| matches!(item, ChatItem::User(_))) else { return };
        let plan = crate::compact::summary_from_reply(&thread.items[user_index + 1..]);
        if plan.is_empty() {
            thread.items.push(ChatItem::Note("routing stopped: the plan was empty".into()));
            return;
        }
        let kept: Vec<ChatItem> = thread.items.drain(user_index + 1..).filter(|item| !matches!(item, ChatItem::Agent(_))).collect();
        thread.items.extend(kept);
        thread.items.push(ChatItem::Plan(plan.clone()));
        let builder_index = self.pool.index_of(&builder_id).filter(|&index| !self.pool.is_limited(index) && !self.pool.is_down(index)).or_else(|| cheapest_account(&self.routing_candidates(), &agent::routing_prefs::cost_order()));
        let Some(builder_index) = builder_index else {
            self.threads[thread_index].items.push(ChatItem::Note("routing stopped: no free account to build the plan; send a message to build it yourself".into()));
            return;
        };
        let builder_name = self.agent_name_of(builder_index);
        self.route_to(thread_index, builder_index, format!("Routed: building the plan on {builder_name}"));
        self.carry_pending[thread_index] = false;
        let reviewer_id = agent::routing_prefs::review_final_enabled().then(|| agent::routing_prefs::strong_account()).filter(|id| !id.is_empty());
        let thread_id = self.threads[thread_index].id.clone();
        self.routes.insert(thread_id, RoutePhase::Building { reviewer_id });
        self.submit(thread_index, build_request(&task, &plan));
        crate::compact::relabel_last_user_message(&mut self.threads[thread_index], "Build from the plan");
    }

    /// The strong account reads the diff once, in its own review thread (the existing "review with worker" call).
    fn review_by_strong(&mut self, thread_index: usize, reviewer_id: Option<String>) {
        let Some(reviewer_id) = reviewer_id else { return };
        let thread = &self.threads[thread_index];
        if thread.changes.is_empty() && thread.files_touched.is_empty() {
            return;
        }
        let thread_id = thread.id.clone();
        let answer = self.call(HubCall::ReviewWithWorker { thread_id, agent_id: Some(reviewer_id) });
        let note = match answer.get("reviewThreadId").and_then(serde_json::Value::as_str) {
            Some(review_id) => format!("Routed: the strong account is reviewing the diff in thread {review_id}"),
            None => format!("Routed: review not started ({})", answer.get("error").and_then(serde_json::Value::as_str).unwrap_or("unknown")),
        };
        self.threads[thread_index].items.push(ChatItem::Note(note));
    }

    /// Composer switch: turns smart routing on or off for this thread only.
    pub(crate) fn set_thread_routing(&mut self, thread_id: &str, on: bool) -> serde_json::Value {
        let Some(thread_index) = self.thread_index_of(thread_id) else { return json!({ "error": "no such thread" }) };
        self.threads[thread_index].route_override = Some(on);
        self.save();
        json!({ "threadId": thread_id, "smartRouting": on })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(index: usize, provider: &str) -> Candidate {
        Candidate { index, provider: provider.into(), limited: false, busy: false, warm: false, quota_step: 0 }
    }

    fn order() -> Vec<String> {
        agent::routing_prefs::effective_cost_order(&[])
    }

    #[test]
    fn a_short_one_file_question_is_small() {
        assert_eq!(classify_task("fix the typo in README.md"), TaskSize::Small);
        assert_eq!(classify_task("rename the variable count to total in src/cart.php"), TaskSize::Small);
        assert_eq!(classify_task("explain what this function does"), TaskSize::Small);
    }

    #[test]
    fn several_files_make_it_large() {
        assert_eq!(classify_task("make src/a.php and src/b.php use the same helper"), TaskSize::Large);
        assert_eq!(files_mentioned("see src/a.php, src/a.php and README.md."), 2);
    }

    #[test]
    fn feature_words_make_it_large() {
        assert_eq!(classify_task("implement a password reset flow"), TaskSize::Large);
        assert_eq!(classify_task("Refactor the order module"), TaskSize::Large);
        assert_eq!(classify_task("add support for dark mode"), TaskSize::Large);
    }

    #[test]
    fn a_long_prompt_is_large_unless_it_only_explains() {
        let long = "word ".repeat(90);
        assert_eq!(classify_task(&long), TaskSize::Large);
        assert_eq!(classify_task(&format!("explain this: {long}")), TaskSize::Small);
    }

    #[test]
    fn version_numbers_and_abbreviations_are_not_files() {
        assert_eq!(files_mentioned("use version 1.5 e.g. the new one, i.e. now"), 0);
        assert_eq!(files_mentioned("see https://example.com/a.html"), 0);
    }

    #[test]
    fn unclear_short_prompts_are_small() {
        assert_eq!(classify_task("make the button blue"), TaskSize::Small);
    }

    #[test]
    fn the_cheapest_provider_wins() {
        let candidates = vec![candidate(0, "codex"), candidate(1, "opencode"), candidate(2, "kiro")];
        assert_eq!(cheapest_account(&candidates, &order()), Some(1));
    }

    #[test]
    fn a_limited_account_is_skipped() {
        let mut cheap = candidate(1, "opencode");
        cheap.limited = true;
        let candidates = vec![candidate(0, "codex"), cheap, candidate(2, "kiro")];
        assert_eq!(cheapest_account(&candidates, &order()), Some(2));
    }

    #[test]
    fn same_provider_prefers_idle_then_warm_then_quota() {
        let mut busy = candidate(0, "opencode");
        busy.busy = true;
        busy.warm = true;
        let mut cold = candidate(1, "opencode");
        cold.quota_step = 1;
        let mut warm = candidate(2, "opencode");
        warm.warm = true;
        warm.quota_step = 5;
        assert_eq!(cheapest_account(&[busy, cold.clone(), warm.clone()], &order()), Some(2));
        let mut warm_used = warm;
        warm_used.warm = false;
        assert_eq!(cheapest_account(&[cold, warm_used], &order()), Some(1));
    }

    #[test]
    fn your_order_beats_the_default_and_unknown_kinds_come_last() {
        let custom = agent::routing_prefs::effective_cost_order(&["codex".to_string()]);
        let candidates = vec![candidate(0, "codex"), candidate(1, "opencode"), candidate(2, "mystery")];
        assert_eq!(cheapest_account(&candidates, &custom), Some(0));
        assert_eq!(cheapest_account(&[candidate(2, "mystery"), candidate(1, "claude")], &order()), Some(1));
    }

    #[test]
    fn nobody_free_gives_none() {
        let mut only = candidate(0, "opencode");
        only.limited = true;
        assert_eq!(cheapest_account(&[only], &order()), None);
        assert_eq!(cheapest_account(&[], &order()), None);
    }

    #[test]
    fn prompts_carry_the_task_and_the_plan() {
        assert!(plan_request("do x").ends_with("Write a step plan only; do not edit files."));
        let build = build_request("do x", "1. step");
        assert!(build.contains("Task:\ndo x") && build.contains("Plan:\n1. step"));
    }
}
