//! Each thread's access level and its project's allowed commands, applied to its live session.

use super::*;
use agent::access::{self, AccessLevel, AccessRequest, RequestKind, SessionAccess, Verdict};
use agent::acp::{PermissionAnswer, allow_option_id, reject_option_id};
use agent::store;
use serde_json::{Value, json};

impl Hub {
    fn access_for(&self, thread_index: usize) -> SessionAccess {
        let thread = &self.threads[thread_index];
        SessionAccess {
            level: thread.access,
            allowed_commands: office::connection::link_holding(&thread.cwd).map(|link| link.allowed_commands).unwrap_or_default(),
            project_root: self.project_folder_of(&thread.cwd).unwrap_or_else(|| thread.cwd.clone()),
            hold_changes: thread.plan_phase().is_read_only(),
        }
    }

    /// Nothing without a session: the next turn sets it up.
    pub(crate) fn sync_session_access(&self, thread_index: usize) {
        let Some(session_id) = self.threads[thread_index].session_id.as_deref() else { return };
        access::set_session_access(session_id, self.access_for(thread_index));
    }

    /// A worker thread has full access, except under a parent that may only read.
    pub(crate) fn child_access(&self, parent_thread_id: Option<&str>) -> AccessLevel {
        let parent = parent_thread_id.and_then(|parent_id| self.thread(parent_id));
        if parent.is_some_and(|parent| parent.access == AccessLevel::ReadOnly) { AccessLevel::ReadOnly } else { AccessLevel::Full }
    }

    /// When the agent's mode stopped asking and the level wants it to ask: the mode to set, noted on the thread.
    pub(super) fn take_asking_mode(&mut self, thread_index: usize) -> Option<(String, Option<String>)> {
        let thread = &mut self.threads[thread_index];
        let offered = thread.modes.iter().map(|mode| mode.id.as_str());
        let mode_id = access::asking_mode(thread.access, thread.current_mode.as_deref(), offered)?.to_string();
        thread.current_mode = Some(mode_id.clone());
        Some((mode_id, thread.mode_config_id.clone()))
    }

    pub(super) fn keep_mode_asking(&mut self, thread_index: usize) {
        let Some(session_id) = self.threads[thread_index].session_id.clone() else { return };
        let Some((mode_id, mode_config_id)) = self.take_asking_mode(thread_index) else { return };
        let agent_index = self.threads[thread_index].agent_index;
        let pool = self.pool.clone();
        tokio::spawn(async move {
            if let Ok(connection) = pool.wake(agent_index).await {
                let _ = connection.set_mode(&session_id, &mode_id, mode_config_id.as_deref()).await;
            }
        });
    }

    /// False when the thread has no session to answer.
    pub(crate) fn send_permission_answer(&mut self, thread_index: usize, request_id: u64, answer: PermissionAnswer) -> bool {
        let thread = &mut self.threads[thread_index];
        thread.pending_permission = None;
        let Some(session_id) = thread.session_id.clone() else { return false };
        let agent_index = thread.agent_index;
        let pool = self.pool.clone();
        tokio::spawn(async move {
            if let Ok(connection) = pool.wake(agent_index).await {
                connection.answer_permission(&session_id, request_id, answer).await;
            }
        });
        true
    }

    /// Answers the waiting prompt when the thread's access now decides it.
    fn answer_decided_prompt(&mut self, thread_index: usize) {
        let access = self.access_for(thread_index);
        let Some(request) = &self.threads[thread_index].pending_permission else { return };
        let asked = AccessRequest {
            kind: RequestKind::from_tool_kind(request.tool_kind.as_deref().unwrap_or_default()),
            command: request.command.clone(),
            paths: request.paths.clone(),
        };
        let option_id = match access::judge(&access, &asked) {
            Verdict::Allow => allow_option_id(&request.options, false),
            Verdict::Deny => reject_option_id(&request.options),
            Verdict::AskUser => None,
        };
        let request_id = request.request_id;
        if let Some(option_id) = option_id {
            self.send_permission_answer(thread_index, request_id, PermissionAnswer::Selected(option_id));
        }
    }

    pub(crate) fn set_thread_access(&mut self, thread_id: &str, level: AccessLevel) -> Value {
        let Some(thread_index) = self.thread_index_of(thread_id) else { return json!({ "error": "no such thread" }) };
        self.threads[thread_index].access = level;
        let mut preferences = store::load_preferences();
        preferences.default_access = level;
        store::save_preferences(&preferences);
        self.sync_session_access(thread_index);
        self.keep_mode_asking(thread_index);
        self.answer_decided_prompt(thread_index);
        self.save();
        json!({ "threadId": thread_id, "access": level })
    }

    pub(crate) fn allow_command(&mut self, thread_id: &str, command: &str) -> Value {
        let Some(thread_index) = self.thread_index_of(thread_id) else { return json!({ "error": "no such thread" }) };
        let added = self.change_allowed_commands(thread_index, command, true);
        if added.get("error").is_none() {
            self.answer_decided_prompt(thread_index);
        }
        added
    }

    pub(crate) fn forget_command(&mut self, thread_id: &str, command: &str) -> Value {
        let Some(thread_index) = self.thread_index_of(thread_id) else { return json!({ "error": "no such thread" }) };
        self.change_allowed_commands(thread_index, command, false)
    }

    fn change_allowed_commands(&mut self, thread_index: usize, command: &str, allow: bool) -> Value {
        let rule = command.trim();
        if rule.is_empty() {
            return json!({ "error": "the command is empty" });
        }
        let cwd = &self.threads[thread_index].cwd;
        let mut link = office::connection::link_holding(cwd).unwrap_or_else(|| {
            let folder = self.project_folder_of(cwd).unwrap_or_else(|| cwd.clone());
            office::ProjectLink { name: agent::projects::short_folder_name(&folder), local_root: folder, auto_backup: true, ..Default::default() }
        });
        link.allowed_commands.retain(|existing| existing != rule);
        if allow {
            link.allowed_commands.push(rule.to_string());
        }
        if let Err(failure) = office::connection::save_link(&link) {
            return json!({ "error": format!("{failure:#}") });
        }
        // Every live session is set again; only those of this project see a difference.
        for index in 0..self.threads.len() {
            self.sync_session_access(index);
        }
        json!({ "allowedCommands": link.allowed_commands })
    }
}
