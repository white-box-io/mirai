//! Watches the pull request linked to a thread: checks and review state, polled every 90 s while a window
//! has focus. All `gh` calls run on blocking worker threads and report back as hub messages.
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use agent::thread::PrLink;
use serde_json::{Value, json};
use crate::pr_status::{self, PrStatus};
use crate::{Hub, HubMessage, calls::error};

pub const PR_WATCH_INTERVAL: Duration = Duration::from_secs(90);
const MAX_CACHED: usize = 256;

#[derive(Default)]
pub struct PrWatch {
    pub active: bool,
    last_poll: HashMap<String, Instant>,
    statuses: HashMap<String, PrStatus>,
    stopped: HashSet<String>,
    /// Threads whose fix prompt is being gathered, so a second press does nothing.
    gathering: HashSet<String>,
}

impl PrWatch {
    pub fn should_poll(&mut self, id: &str) -> bool {
        if !self.active || self.stopped.contains(id) { return false; }
        let now = Instant::now();
        if self.last_poll.get(id).is_some_and(|last| now.duration_since(*last) < PR_WATCH_INTERVAL) { return false; }
        self.last_poll.insert(id.into(), now);
        if self.last_poll.len() > MAX_CACHED { if let Some(key) = self.last_poll.keys().next().cloned() { self.last_poll.remove(&key); } }
        true
    }
    pub fn update(&mut self, id: &str, status: PrStatus) -> bool {
        if Self::should_stop(&status) { self.stopped.insert(id.to_string()); }
        if self.statuses.get(id) == Some(&status) { return false; }
        self.statuses.insert(id.into(), status);
        if self.statuses.len() > MAX_CACHED { if let Some(key) = self.statuses.keys().find(|key| *key != id).cloned() { self.statuses.remove(&key); } }
        true
    }
    pub fn should_stop(status: &PrStatus) -> bool { matches!(status.state.to_ascii_lowercase().as_str(), "merged" | "closed") }
    pub fn forget(&mut self, id: &str) { self.last_poll.remove(id); self.statuses.remove(id); self.stopped.remove(id); }
    pub fn activate(&mut self, active: bool) { self.active = active; }
    pub fn status(&self, id: &str) -> Option<&PrStatus> { self.statuses.get(id) }
}

/// Builds the fix prompt: failed check logs (last lines of each job) and open review comments.
fn gather_fix_prompt(link: &PrLink, include_checks: bool, include_comments: bool) -> Result<String, String> {
    let folder = PathBuf::from(&link.folder);
    let status = pr_status::pr_for_branch(&folder)?.ok_or("pull request not found")?;
    let failures = if include_checks {
        status.failed.iter().map(|check| {
            let log = check.run_id.as_deref().and_then(|run| pr_status::failed_check_logs(&folder, run).ok()).unwrap_or_else(|| "(no log available)".into());
            (check.name.clone(), log)
        }).collect()
    } else { Vec::new() };
    let comments = if include_comments { pr_status::review_comments(&folder, link.number)? } else { Vec::new() };
    if failures.is_empty() && comments.is_empty() { return Err("nothing to fix: no failed checks or open review comments".into()); }
    Ok(pr_status::fix_prompt(&failures, &comments))
}

impl Hub {
    pub(crate) fn thread_set_pr(&mut self, thread_id: String, pr: PrLink) -> Value {
        let Some(index) = self.thread_index_of(&thread_id) else { return error("no such thread") };
        self.pr_watch.forget(&thread_id);
        self.threads[index].pr = Some(pr);
        self.save();
        self.refresh_revision();
        json!({ "threadId": thread_id, "saved": true })
    }

    /// Starts gathering checks and comments in the background; the prompt is sent when it arrives.
    pub(crate) fn thread_send_pr_fixes(&mut self, thread_id: String, include_checks: bool, include_comments: bool) -> Value {
        let Some(thread) = self.thread(&thread_id) else { return error("no such thread") };
        let Some(link) = thread.pr.clone() else { return error("thread has no pull request") };
        if !self.pr_watch.gathering.insert(thread_id.clone()) { return json!({ "gathering": true }); }
        self.refresh_revision();
        let messages = self.messages.clone();
        tokio::task::spawn_blocking(move || {
            let prompt = gather_fix_prompt(&link, include_checks, include_comments);
            let _ = messages.send(HubMessage::PrFixesReady { thread_id, prompt });
        });
        json!({ "gathering": true })
    }

    pub(crate) fn on_pr_fixes_ready(&mut self, thread_id: String, prompt: Result<String, String>) {
        self.pr_watch.gathering.remove(&thread_id);
        match prompt {
            Ok(prompt) => { self.send_message(thread_id, prompt); }
            Err(problem) => self.show_notice("Pull request fixes", &problem),
        }
        self.refresh_revision();
    }

    pub fn set_pr_watch_active(&mut self, active: bool) { self.pr_watch.activate(active); }
    pub fn pr_status(&self, thread_id: &str) -> Option<&PrStatus> { self.pr_watch.status(thread_id) }
    pub fn pr_fixes_gathering(&self, thread_id: &str) -> bool { self.pr_watch.gathering.contains(thread_id) }

    /// Called from the tick: starts one background `gh pr view` for each linked thread that is due.
    pub(crate) fn poll_pr_statuses(&mut self) {
        if !self.pr_watch.active { return; }
        let due: Vec<(String, String)> = self.threads.iter()
            .filter_map(|thread| thread.pr.as_ref().map(|pr| (thread.id.clone(), pr.folder.clone())))
            .collect();
        for (thread_id, folder) in due {
            if !self.pr_watch.should_poll(&thread_id) { continue; }
            let messages = self.messages.clone();
            tokio::task::spawn_blocking(move || {
                let status = pr_status::pr_for_branch(std::path::Path::new(&folder));
                let _ = messages.send(HubMessage::PrStatusRead { thread_id, status });
            });
        }
    }

    pub(crate) fn on_pr_status_read(&mut self, thread_id: String, status: Result<Option<PrStatus>, String>) {
        if let Ok(Some(status)) = status {
            if self.pr_watch.update(&thread_id, status) { self.refresh_revision(); }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn status(state: &str) -> PrStatus { PrStatus { number: 1, url: String::new(), state: state.into(), branch: String::new(), review_decision: None, passed: vec![], failed: vec![], pending: vec![] } }
    #[test]
    fn stops_on_merged_or_closed() {
        assert!(PrWatch::should_stop(&status("MERGED")));
        assert!(PrWatch::should_stop(&status("CLOSED")));
        assert!(!PrWatch::should_stop(&status("OPEN")));
    }
    #[test]
    fn polls_only_when_active_and_due() {
        let mut watch = PrWatch::default();
        assert!(!watch.should_poll("t"));
        watch.activate(true);
        assert!(watch.should_poll("t"));
        assert!(!watch.should_poll("t"));
        watch.update("t", status("MERGED"));
        watch.last_poll.clear();
        assert!(!watch.should_poll("t"));
    }
}
