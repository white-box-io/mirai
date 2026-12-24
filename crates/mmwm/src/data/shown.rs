//! What the shown page needs beside the sidebar's data: the composer's facts, the thread panel's facts and a
//! stamp of the chat. Each is compared with the last one, so a page part is drawn again only when it changed.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::Instant;

use agent::access::AccessLevel;
use agent::thread::{ChatItem, Thread};
use hub::Hub;

use super::projects::{account_name, project_name, short_account_name, thread_title};
use super::thread_status::{RowPhase, row_phase};

/// Chat items at the end that can still change while a reply runs.
const LIVE_ITEMS: usize = 3;

/// A message you sent while the agent works.
#[derive(Clone, Debug, PartialEq)]
pub struct WaitingMessage {
    pub text: String,
    /// Goes when the turn ends; the others go in at the agent's next step.
    pub after_turn: bool,
}

/// The turn running now: what the agent is on, and since when.
#[derive(Clone, Debug, PartialEq)]
pub struct WorkingNow {
    pub label: String,
    pub since: Instant,
}

/// One account a new thread can start on.
#[derive(Clone, Debug, PartialEq)]
pub struct HomeAccount {
    pub id: String,
    pub name: String,
    pub provider: String,
    pub ready: bool,
    pub checked: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ComposerFacts {
    pub running: bool,
    pub working: Option<WorkingNow>,
    pub waiting: Vec<WaitingMessage>,
    pub project: String,
    pub workers: usize,
    pub files: usize,
    /// None on Home: the level new threads start on is kept by the access menu.
    pub access: Option<AccessLevel>,
    pub can_compact: bool,
    /// Tokens in the context now, and how many fit.
    pub context: Option<(u64, u64)>,
    /// Home only: the accounts to start on, one provider after the other.
    pub accounts: Vec<HomeAccount>,
    /// Moves when the model chip would look different.
    chip_stamp: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChangeRow {
    pub path: String,
    pub file_name: String,
    pub added: usize,
    pub removed: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct WorkerRow {
    pub thread_id: String,
    pub name: String,
    pub agent: String,
    pub provider: String,
    pub phase: RowPhase,
}

/// The thread's pull request; the counts are zero until GitHub was asked.
#[derive(Clone, Debug, PartialEq)]
pub struct PrFacts {
    pub number: u64,
    pub url: String,
    pub failed: usize,
    pub passed: usize,
    pub pending: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PanelFacts {
    /// (step, status pending|in_progress|completed).
    pub plan: Vec<(String, String)>,
    pub changes: Vec<ChangeRow>,
    pub added: usize,
    pub removed: usize,
    pub workers: Vec<WorkerRow>,
    pub project: String,
    pub pr: Option<PrFacts>,
}

/// The shown thread (or Home) as plain data.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    pub composer: ComposerFacts,
    pub panel: PanelFacts,
    pub chat_stamp: u64,
}

pub fn file_name(path: &str) -> String {
    path.rsplit(['/', '\\']).next().unwrap_or(path).to_string()
}

fn workers_of<'a>(hub: &'a Hub, thread_id: &'a str) -> impl Iterator<Item = &'a Thread> {
    hub.threads.iter().filter(move |thread| thread.parent_thread_id.as_deref() == Some(thread_id))
}

fn chip_stamp(hub: &Hub, thread: &Thread) -> u64 {
    let mut hasher = DefaultHasher::new();
    (thread.agent_index, &thread.model, &thread.wanted_model, &thread.effort, thread.efforts.len(), thread.models.len()).hash(&mut hasher);
    (thread.session_opening, thread.session_id.is_some(), thread.session_error.is_some(), hub.pool.all_agents().len()).hash(&mut hasher);
    hasher.finish()
}

fn waiting_messages(thread: &Thread) -> Vec<WaitingMessage> {
    thread.follow_ups.iter().enumerate().map(|(index, text)| WaitingMessage { text: text.clone(), after_turn: thread.waits_for_end(index) }).collect()
}

/// The plan step in progress, else the latest tool call. None while a question waits on you.
fn working_now(thread: &Thread) -> Option<WorkingNow> {
    if row_phase(thread) != RowPhase::Working {
        return None;
    }
    let step = thread.plan.iter().find(|(_, status)| status == "in_progress").map(|(step, _)| step.clone());
    let tool = || {
        thread.items.iter().rev().take_while(|item| !matches!(item, ChatItem::User(_))).find_map(|item| match item {
            ChatItem::Tool { title, .. } => Some(title.lines().next().unwrap_or_default().to_string()),
            _ => None,
        })
    };
    let label = step.or_else(tool).filter(|label| !label.trim().is_empty()).unwrap_or_else(|| "Working".into());
    Some(WorkingNow { label, since: thread.turn_started? })
}

fn pr_facts(hub: &Hub, thread: &Thread) -> Option<PrFacts> {
    let pr = thread.pr.as_ref()?;
    let count = |pick: fn(&hub::pr_status::PrStatus) -> usize| hub.pr_status(&thread.id).map(pick).unwrap_or(0);
    Some(PrFacts { number: pr.number, url: pr.url.clone(), failed: count(|status| status.failed.len()), passed: count(|status| status.passed.len()), pending: count(|status| status.pending.len()) })
}

fn thread_composer(hub: &Hub, thread: &Thread) -> ComposerFacts {
    ComposerFacts {
        running: thread.is_busy(),
        working: working_now(thread),
        waiting: waiting_messages(thread),
        project: project_name(hub, &thread.cwd),
        workers: workers_of(hub, &thread.id).count(),
        files: thread.changes.len(),
        access: Some(thread.access),
        can_compact: thread.commands.iter().any(|command| command.name == "compact"),
        context: thread.context.used_tokens.zip(thread.context.window_tokens).filter(|(used, _)| *used > 0),
        accounts: Vec::new(),
        chip_stamp: chip_stamp(hub, thread),
    }
}

fn home_accounts(hub: &Hub, picked: Option<&str>) -> Vec<HomeAccount> {
    let chosen = picked.and_then(|agent_id| hub.pool.index_of(agent_id)).unwrap_or(hub.default_agent);
    let mut accounts: Vec<HomeAccount> = hub
        .pool
        .all_agents()
        .iter()
        .enumerate()
        .filter(|(_, slot)| !slot.hidden.load(std::sync::atomic::Ordering::Relaxed))
        .map(|(index, slot)| HomeAccount {
            id: slot.spec.id.clone(),
            name: short_account_name(&slot.spec.display_name),
            provider: slot.spec.provider.clone(),
            ready: slot.status.lock().map(|status| status.limit.is_none()).unwrap_or(true),
            checked: index == chosen,
        })
        .collect();
    // Each provider's accounts together, in pool order.
    accounts.sort_by(|left, right| left.provider.cmp(&right.provider));
    accounts
}

fn home_composer(hub: &Hub, folder: &str, picked_agent: Option<&str>) -> ComposerFacts {
    let working = |thread: &&Thread| agent::projects::same_folder(&thread.cwd, folder) && row_phase(thread) == RowPhase::Working;
    ComposerFacts { project: project_name(hub, folder), workers: hub.threads.iter().filter(working).count(), accounts: home_accounts(hub, picked_agent), ..Default::default() }
}

fn panel_facts(hub: &Hub, thread: &Thread) -> PanelFacts {
    let changes: Vec<ChangeRow> =
        thread.changes.iter().map(|change| ChangeRow { path: change.path.clone(), file_name: file_name(&change.path), added: change.added, removed: change.removed }).collect();
    let workers = workers_of(hub, &thread.id).map(|worker| WorkerRow {
        thread_id: worker.id.clone(),
        name: thread_title(worker),
        agent: account_name(hub, worker),
        provider: hub.pool.agent(worker.agent_index).spec.provider.clone(),
        phase: row_phase(worker),
    });
    PanelFacts {
        plan: thread.plan.clone(),
        added: changes.iter().map(|change| change.added).sum(),
        removed: changes.iter().map(|change| change.removed).sum(),
        changes,
        workers: workers.collect(),
        project: project_name(hub, &thread.cwd),
        pr: pr_facts(hub, thread),
    }
}

fn hash_item(hasher: &mut DefaultHasher, item: &ChatItem) {
    std::mem::discriminant(item).hash(hasher);
    match item {
        ChatItem::User(text) | ChatItem::Agent(text) | ChatItem::Thought(text) | ChatItem::Note(text) | ChatItem::Error(text) | ChatItem::Compacted(text) | ChatItem::Plan(text) => text.len().hash(hasher),
        ChatItem::Tool { status, details, title, .. } => (status, title, details.input.len(), details.output.len()).hash(hasher),
        ChatItem::Cached { text, .. } => text.len().hash(hasher),
        ChatItem::Checks { results, skipped } => (results.len(), skipped.len()).hash(hasher),
    }
}

/// Moves when the chat would look different. A tool can still finish while later ones run, so every tool of
/// the running turn counts, not only the last items.
fn chat_stamp(thread: &Thread) -> u64 {
    let mut hasher = DefaultHasher::new();
    (&thread.id, thread.items.len(), row_phase(thread) as u8, thread.turns, thread.is_busy()).hash(&mut hasher);
    let turn_start = thread.items.iter().rposition(|item| matches!(item, ChatItem::User(_))).unwrap_or(0);
    let from = if thread.is_busy() { turn_start } else { thread.items.len().saturating_sub(LIVE_ITEMS) };
    for item in &thread.items[from.min(thread.items.len())..] {
        hash_item(&mut hasher, item);
    }
    for change in &thread.changes {
        (change.added, change.removed).hash(&mut hasher);
    }
    thread.steered.len().hash(&mut hasher);
    (thread.pending_permission.as_ref().map(|request| request.request_id), thread.last_turn).hash(&mut hasher);
    hasher.finish()
}

pub fn shown(hub: &Hub, thread_id: Option<&str>, home_folder: &str, home_agent: Option<&str>) -> Shown {
    match thread_id.and_then(|thread_id| hub.thread(thread_id)) {
        Some(thread) => Shown { composer: thread_composer(hub, thread), panel: panel_facts(hub, thread), chat_stamp: chat_stamp(thread) },
        None => Shown { composer: home_composer(hub, home_folder, home_agent), ..Default::default() },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn file_name_takes_the_last_part() {
        assert_eq!(file_name("crates/workspace/src/activity_bar.rs"), "activity_bar.rs");
        assert_eq!(file_name("C:\\a\\b.rs"), "b.rs");
    }

    #[::core::prelude::v1::test]
    fn the_chat_stamp_moves_only_when_the_chat_does() {
        let mut thread = Thread::new(0, "C:\\work".into());
        thread.items.push(ChatItem::User("go".into()));
        let before = chat_stamp(&thread);
        assert_eq!(before, chat_stamp(&thread));
        thread.items.push(ChatItem::Agent("done".into()));
        assert_ne!(before, chat_stamp(&thread));
    }
}
