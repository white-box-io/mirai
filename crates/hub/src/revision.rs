//! Cheap fingerprints of the hub state: one for what the window shows, one per thread for saving.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use agent::changes::{DiffLineKind, FileChange};
use agent::thread::{ChatItem, PlanModeState, Review, Thread, ThreadState};

use crate::Hub;

fn state_id(state: ThreadState) -> u8 {
    match state {
        ThreadState::Idle => 0,
        ThreadState::Running => 1,
        ThreadState::Failed => 2,
    }
}

fn review_id(review: Review) -> u8 {
    match review {
        Review::None => 0,
        Review::Waiting => 1,
        Review::Approved => 2,
        Review::FixSent => 3,
    }
}

fn hash_plan_mode(hasher: &mut DefaultHasher, plan: &Option<PlanModeState>) {
    match plan {
        None => 0u8.hash(hasher),
        Some(plan) => {
            (1u8, std::mem::discriminant(&plan.phase), plan.steps.len(), plan.research_lines.len()).hash(hasher);
            plan.restore_mode.as_ref().map_or(0, String::len).hash(hasher);
        }
    }
}

fn agent_state_id(state: agent::pool::AgentState) -> u8 {
    use agent::pool::AgentState;
    match state {
        AgentState::Stopped => 0,
        AgentState::Starting => 1,
        AgentState::Ready => 2,
        AgentState::Busy => 3,
        AgentState::Frozen => 4,
        AgentState::Down => 5,
    }
}

fn hash_pool(hasher: &mut DefaultHasher, hub: &Hub) {
    let agents = hub.pool.all_agents();
    agents.len().hash(hasher);
    hub.pool.warm_count().hash(hasher);
    for slot in &agents {
        slot.hidden.load(std::sync::atomic::Ordering::Relaxed).hash(hasher);
        let Ok(status) = slot.status.lock() else { continue };
        (agent_state_id(status.state), status.limit.is_some(), status.quota.is_some()).hash(hasher);
        (status.usage.ram_bytes, status.busy_turns, status.opening_sessions).hash(hasher);
    }
    hub.turns_today.len().hash(hasher);
    let mut turns_today: u32 = 0;
    for (_, count) in hub.turns_today.values() {
        turns_today = turns_today.wrapping_add(*count);
    }
    turns_today.hash(hasher);
    (hub.default_agent, hub.keep_agents_ready, &hub.keep_warm_accounts).hash(hasher);
    (hub.kaggle_status.is_some(), hub.kaggle_checking, hub.kaggle_error.is_some(), hub.kaggle_checked_at).hash(hasher);
}

fn line_kind_id(kind: DiffLineKind) -> u8 {
    match kind {
        DiffLineKind::Added => 0,
        DiffLineKind::Removed => 1,
        DiffLineKind::Context => 2,
        DiffLineKind::Hunk => 3,
    }
}

fn hash_item(hasher: &mut DefaultHasher, item: &ChatItem) {
    match item {
        ChatItem::User(text) => (0u8, text).hash(hasher),
        ChatItem::Agent(text) => (1u8, text).hash(hasher),
        ChatItem::Thought(text) => (2u8, text).hash(hasher),
        ChatItem::Tool { id, title, kind, status, details } => {
            (3u8, id, title, kind, status, &details.input, &details.output).hash(hasher);
        }
        ChatItem::Note(text) => (4u8, text).hash(hasher),
        ChatItem::Error(text) => (5u8, text).hash(hasher),
        ChatItem::Compacted(text) => (6u8, text).hash(hasher),
        ChatItem::Plan(text) => (7u8, text).hash(hasher),
        ChatItem::Cached { text, saved_at } => (8u8, text, saved_at).hash(hasher),
        ChatItem::Checks { results, skipped } => (9u8, results, skipped).hash(hasher),
    }
}

/// Only the length and kind of an item, so a streaming update is cheap to spot.
fn hash_item_brief(hasher: &mut DefaultHasher, item: &ChatItem) {
    match item {
        ChatItem::User(text) => (0u8, text.len()).hash(hasher),
        ChatItem::Agent(text) => (1u8, text.len()).hash(hasher),
        ChatItem::Thought(text) => (2u8, text.len()).hash(hasher),
        ChatItem::Tool { status, details, .. } => (3u8, status, details.input.len(), details.output.len()).hash(hasher),
        ChatItem::Note(text) => (4u8, text.len()).hash(hasher),
        ChatItem::Error(text) => (5u8, text.len()).hash(hasher),
        ChatItem::Compacted(text) => (6u8, text.len()).hash(hasher),
        ChatItem::Plan(text) => (7u8, text.len()).hash(hasher),
        ChatItem::Cached { text, saved_at } => (8u8, text.len(), saved_at).hash(hasher),
        ChatItem::Checks { results, skipped } => (9u8, results.len(), skipped.len()).hash(hasher),
    }
}

fn hash_changes(hasher: &mut DefaultHasher, changes: &[FileChange]) {
    changes.len().hash(hasher);
    for change in changes {
        (&change.path, change.added, change.removed, change.from_disk).hash(hasher);
        change.lines.len().hash(hasher);
        for (kind, text) in &change.lines {
            (line_kind_id(*kind), text).hash(hasher);
        }
    }
}

fn hash_changes_brief(hasher: &mut DefaultHasher, changes: &[FileChange]) {
    changes.len().hash(hasher);
    for change in changes {
        (&change.path, change.added, change.removed).hash(hasher);
    }
}

fn hash_thread_state(hasher: &mut DefaultHasher, thread: &Thread) {
    (&thread.id, &thread.title, &thread.parent_thread_id, &thread.cwd, &thread.group_id).hash(hasher);
    (state_id(thread.state), thread.turns, thread.archived).hash(hasher);
    (thread.queued_prompt.is_some(), thread.session_id.is_some(), thread.session_opening, thread.agent_index).hash(hasher);
    (&thread.model, &thread.wanted_model, &thread.effort, thread.efforts.len(), thread.follow_ups.len()).hash(hasher);
    (thread.live_inbox.len(), thread.steered.len()).hash(hasher);
    thread.items.len().hash(hasher);
    let recent = thread.items.len().saturating_sub(3);
    for item in &thread.items[recent..] {
        hash_item_brief(hasher, item);
    }
    hash_changes_brief(hasher, &thread.changes);
    thread.pending_permission.as_ref().map(|request| request.request_id).hash(hasher);
    thread.plan.len().hash(hasher);
    for (_, status) in &thread.plan {
        status.hash(hasher);
    }
    (thread.pinned, thread.seen_turns, thread.review_notes.len()).hash(hasher);
    (&thread.current_mode, thread.modes.len(), thread.commands.len(), thread.access).hash(hasher);
    (thread.files_touched.len(), thread.context.used_tokens, thread.context.window_tokens).hash(hasher);
    (thread.route_override, review_id(thread.review)).hash(hasher);
    hash_plan_mode(hasher, &thread.plan_mode);
}

/// Digest of everything the window draws from the hub. Equal digests mean no redraw is needed.
pub fn visible_digest(hub: &Hub) -> u64 {
    let mut hasher = DefaultHasher::new();
    (&hub.workspace, &hub.workspaces).hash(&mut hasher);
    hub.project_workspaces.hash(&mut hasher);
    for project in &hub.projects {
        (&project.title, &project.folder, &project.worker_rules, &project.pinned_files, &project.check_command).hash(&mut hasher);
    }
    (&hub.own_projects, &hub.folded_projects, &hub.archived_projects, &hub.project_names).hash(&mut hasher);
    for group in &hub.groups.groups {
        (&group.id, &group.project, &group.name, std::mem::discriminant(&group.color)).hash(&mut hasher);
    }
    (&hub.recent_folders, &hub.working_folder, hub.dark_theme, &hub.notice).hash(&mut hasher);
    hash_pool(&mut hasher, hub);
    for project in &hub.projects {
        let (rows, running) = hub.project_problems(&project.folder);
        for row in &rows { (&row.path, row.line, row.column, &row.message, &row.check).hash(&mut hasher); }
        running.hash(&mut hasher);
    }
    hub.threads.len().hash(&mut hasher);
    for thread in &hub.threads {
        hash_thread_state(&mut hasher, thread);
    }
    for team in &hub.teams {
        (&team.id, team.next_post_id, team.seen_post_id, team.paused, team.members.len(), team.waiting_requests()).hash(&mut hasher);
    }
    hasher.finish()
}

/// Digest of one thread's saved fields. Equal digests mean the saved copy can be reused.
pub fn save_fingerprint(thread: &Thread, agent_id: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    (&thread.id, &thread.title, agent_id, &thread.cwd, thread.archived, thread.turns, thread.tool_calls).hash(&mut hasher);
    (&thread.wanted_model, &thread.model, &thread.owned_files, &thread.session_file, &thread.continue_from_file).hash(&mut hasher);
    (&thread.parent_thread_id, thread.started_by_task, thread.route_override).hash(&mut hasher);
    (&thread.files_touched, &thread.follow_ups, &thread.sent_at, &thread.steered).hash(&mut hasher);
    (thread.pinned, thread.seen_turns, thread.access).hash(&mut hasher);
    hash_changes(&mut hasher, &thread.changes);
    let last_active = thread.last_active_at.duration_since(std::time::UNIX_EPOCH).map(|since| since.as_secs()).unwrap_or(0);
    last_active.hash(&mut hasher);
    review_id(thread.review).hash(&mut hasher);
    hash_plan_mode(&mut hasher, &thread.plan_mode);
    thread.items.len().hash(&mut hasher);
    for item in &thread.items {
        hash_item(&mut hasher, item);
    }
    hasher.finish()
}
