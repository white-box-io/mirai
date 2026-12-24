//! Task chains: steps that run one after another in the same project, each on its own thread.
//! The next step starts when the one before finishes well, and gets the previous step's last reply
//! as context. A failed step stops the chain.
//! Waiting chain steps are saved between Mirai runs.

use std::collections::VecDeque;

use agent::thread::{ChatItem, ThreadState};
use serde_json::{Value, json};

use crate::Hub;

const CARRIED_REPLY_CHARS: usize = 1500;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ChainStep {
    pub agent_id: String,
    pub prompt: String,
    #[serde(default)]
    pub template: Option<String>,
    /// Files the step may change (needed in office-locked projects).
    #[serde(default)]
    pub owns: Vec<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Chain {
    pub id: String,
    pub cwd: String,
    /// The thread of the step running now.
    pub current_thread: String,
    pub waiting: VecDeque<ChainStep>,
    /// The thread that started the chain; every step is its worker.
    #[serde(default)]
    pub parent_thread_id: Option<String>,
    #[serde(default)]
    pub paused_by_restart: bool,
}

/// A step that has not started yet, for the Board's Queued column.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct WaitingStep {
    pub chain_id: String,
    pub position: usize,
    pub title: String,
    pub agent_id: String,
    pub cwd: String,
    pub after_title: String,
}

fn short_title(prompt: &str) -> String {
    let first_line = prompt.lines().find(|line| !line.trim().is_empty() && !line.trim_start().starts_with('#')).unwrap_or(prompt).trim();
    first_line.chars().take(60).collect()
}

impl Hub {
    pub(crate) fn start_chain(&mut self, cwd: Option<String>, steps: Vec<ChainStep>, parent_thread_id: Option<String>) -> Value {
        let mut waiting: VecDeque<ChainStep> = steps.into();
        let Some(first) = waiting.pop_front() else { return json!({ "error": "steps is empty" }) };
        let started = self.start_task(first.agent_id, first.prompt, cwd, None, first.owns, first.template, parent_thread_id.clone());
        let Some(thread_id) = started.get("threadId").and_then(Value::as_str).map(String::from) else { return started };
        let cwd = self.thread(&thread_id).map(|thread| thread.cwd.clone()).unwrap_or_default();
        let chain_id = format!("chain-{}", chrono::Local::now().timestamp_millis());
        let steps_left = waiting.len();
        self.chains.push(Chain { id: chain_id.clone(), cwd, current_thread: thread_id.clone(), waiting, parent_thread_id, paused_by_restart: false });
        self.save_chains_in_background();
        json!({ "chainId": chain_id, "firstThreadId": thread_id, "stepsWaiting": steps_left })
    }

    /// Called when a turn ends. Moves the chain on, or stops it when the step failed.
    pub(crate) fn continue_chain(&mut self, thread_index: usize, ok: bool) {
        let thread_id = self.threads[thread_index].id.clone();
        let Some(position) = self.chains.iter().position(|chain| chain.current_thread == thread_id) else { return };
        if self.chains[position].paused_by_restart { return; }
        if !ok {
            let chain = self.chains.remove(position);
            let note = format!("chain stopped: this step failed, {} later step(s) not started", chain.waiting.len());
            self.threads[thread_index].items.push(ChatItem::Error(note));
            self.notify_user("Task chain stopped", &self.threads[thread_index].title.clone());
            self.save_chains_in_background();
            return;
        }
        self.start_next_step(position);
    }

    fn start_next_step(&mut self, position: usize) {
        let previous_reply = self.thread(&self.chains[position].current_thread).map(last_reply).unwrap_or_default();
        let Some(step) = self.chains[position].waiting.pop_front() else {
            self.chains.remove(position);
            self.save_chains_in_background();
            return;
        };
        let prompt = if previous_reply.is_empty() {
            step.prompt
        } else {
            format!("{}\n\nThe step before this one ended with:\n<previous-step>\n{previous_reply}\n</previous-step>", step.prompt.trim_end())
        };
        let cwd = self.chains[position].cwd.clone();
        let parent_thread_id = self.chains[position].parent_thread_id.clone();
        let started = self.start_task(step.agent_id, prompt, Some(cwd), None, step.owns, step.template, parent_thread_id);
        match started.get("threadId").and_then(Value::as_str) {
            Some(thread_id) => {
                self.chains[position].current_thread = thread_id.to_string();
                if self.chains[position].waiting.is_empty() {
                    // Last step: nothing waits on it any more.
                    self.chains.remove(position);
                }
            }
            None => {
                let chain = self.chains.remove(position);
                let problem = started.get("error").and_then(Value::as_str).unwrap_or("could not start").to_string();
                self.notice = Some(format!("chain {} stopped: next step could not start ({problem})", chain.id));
            }
        }
        self.save_chains_in_background();
    }

    pub fn waiting_chain_steps(&self) -> Vec<WaitingStep> {
        let mut steps = Vec::new();
        for chain in &self.chains {
            let mut after_title = self.thread(&chain.current_thread).map(|thread| thread.title.clone()).unwrap_or_default();
            for (position, step) in chain.waiting.iter().enumerate() {
                let title = short_title(&step.prompt);
                steps.push(WaitingStep {
                    chain_id: chain.id.clone(),
                    position,
                    title: title.clone(),
                    agent_id: step.agent_id.clone(),
                    cwd: chain.cwd.clone(),
                    after_title: after_title.clone(),
                });
                after_title = title;
            }
        }
        steps
    }

    pub(crate) fn chains_json(&self) -> Value {
        let rows: Vec<Value> = self
            .chains
            .iter()
            .map(|chain| {
                let running = self.thread(&chain.current_thread).is_some_and(|thread| thread.state == ThreadState::Running);
                json!({
                    "chainId": chain.id,
                    "cwd": chain.cwd,
                    "currentThreadId": chain.current_thread,
                    "currentRunning": running,
                    "paused": chain.paused_by_restart,
                    "stepsWaiting": chain.waiting.iter().map(|step| short_title(&step.prompt)).collect::<Vec<_>>(),
                })
            })
            .collect();
        json!({ "chains": rows })
    }

    pub(crate) fn cancel_chain(&mut self, chain_id: &str) -> Value {
        let before = self.chains.len();
        self.chains.retain(|chain| chain.id != chain_id);
        if self.chains.len() != before { self.save_chains_in_background(); }
        if self.chains.len() == before { json!({ "error": "no such chain" }) } else { json!({ "cancelled": chain_id }) }
    }

    pub(crate) fn resume_chain(&mut self, chain_id: &str) -> Value {
        let Some(position) = self.chains.iter().position(|chain| chain.id == chain_id) else { return json!({ "error": "no such chain" }) };
        if !self.chains[position].paused_by_restart { return json!({ "error": "chain is not paused" }); }
        self.chains[position].paused_by_restart = false;
        self.start_next_step(position);
        json!({ "resumed": chain_id })
    }

    /// Chains paused by a restart whose last step ran in this thread or that this thread started: (chain id, steps waiting).
    pub fn paused_chains_for(&self, thread_id: &str) -> Vec<(String, usize)> {
        self.chains
            .iter()
            .filter(|chain| chain.paused_by_restart && (chain.current_thread == thread_id || chain.parent_thread_id.as_deref() == Some(thread_id)))
            .map(|chain| (chain.id.clone(), chain.waiting.len()))
            .collect()
    }

    fn save_chains_in_background(&self) {
        crate::chains_store::save_in_background(self.chains.clone());
    }
}

fn last_reply(thread: &agent::thread::Thread) -> String {
    let reply = thread
        .items
        .iter()
        .rev()
        .find_map(|item| match item {
            ChatItem::Agent(text) => Some(text.clone()),
            _ => None,
        })
        .unwrap_or_default();
    let trimmed: String = reply.chars().take(CARRIED_REPLY_CHARS).collect();
    trimmed.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_skip_brain_tags() {
        assert_eq!(short_title("#brain:code\nFix the login bug\nmore"), "Fix the login bug");
    }

    #[test]
    fn short_title_truncates_at_sixty_characters() {
        assert_eq!(short_title(&"a".repeat(61)).len(), 60);
    }
}
