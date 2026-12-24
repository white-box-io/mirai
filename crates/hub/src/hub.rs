//! Mirai's brain. One `Hub` owns the agent pool, threads, projects and workspaces.
//! It runs on a tokio task (`runner.rs`); the window, the Claude panel and mirai-mcp send it `HubCall`s
//! and read its state through `HubHandle`.

mod cached_answers;
mod calls;
mod chains;
mod chains_store;
mod compact;
mod delta_attach;
mod family;
mod live_diff;
mod memory;
mod owns_guard;
mod output_trim;
mod plan_mode;
mod pr_watch;
pub mod pr_status;
mod project_checks;
mod project_problems;
mod repo_outline;
mod revision;
mod review_send;
mod reviewer;
mod routing;
mod runner;
mod teams;
mod thread_groups;
mod turns;
mod upload_groups;
mod workspaces;

pub use calls::{HubCall, ProjectCall, scorecard_json, windows_folder};
pub use thread_groups::{GroupColor, ThreadGroup, next_recent};
pub use chains::{ChainStep, WaitingStep};
pub use plan_mode::{may_run_tool, plan_mode_json, steps_json};
pub use project_checks::checks_json as project_checks_json;
pub use runner::{HubHandle, start};
pub use teams::{save_team_template, team_templates};
pub use turns::relative_path;
pub use upload_groups::{touched_by_thread, upload_groups};

use agent::acp::SessionInfo;
use agent::brain;
use agent::pool::Pool;
use agent::store;
use agent::thread::Thread;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc;

/// Results of background work, sent back to the hub.
pub enum HubMessage {
    SessionOpened { thread_index: usize, agent_index: usize, info: SessionInfo },
    SpareOpened { agent_index: usize, cwd: String, info: Option<SessionInfo> },
    SessionFailed { thread_index: usize, error: String },
    /// Ok(new model), or Err((model to go back to, why it failed)). `session_id` says which session was changed.
    ModelChanged { thread_index: usize, session_id: String, model: Result<String, (Option<String>, String)> },
    TurnDone { thread_index: usize, generation: u64, failure: Option<String> },
    /// The agent was asked to take a message into its running turn: it did, or it did not.
    Steered { thread_id: String, generation: u64, text: String },
    SteerFailed { thread_id: String, generation: u64, text: String },
    /// A limited account was pinged; `back` = it answered normally.
    LimitPinged { agent_index: usize, back: bool },
    KaggleChecked { status: Result<agent::kaggle::KaggleStatus, String> },
    /// The project's check commands finished after a turn.
    ProjectChecksDone { thread_id: String, outcomes: Vec<office::checks::CheckOutcome>, problems: Vec<(String, Vec<String>, Vec<office::check_problems::ProjectProblem>)> },
    ProjectRunDone { project: String, outcomes: Vec<(office::checks::SelectedCheck, office::checks::CheckOutcome)> },
    DiskDiffs { thread_index: usize, changes: Vec<agent::changes::FileChange> },
    /// A background `gh pr view` for a thread's linked pull request finished.
    PrStatusRead { thread_id: String, status: Result<Option<pr_status::PrStatus>, String> },
    /// The fix prompt (failed checks and review comments) for a thread's pull request is ready.
    PrFixesReady { thread_id: String, prompt: Result<String, String> },
    /// A call from the window, the Claude panel or mirai-mcp; the answer goes back as JSON.
    Call { call: HubCall, reply: Option<tokio::sync::oneshot::Sender<Value>> },
}

pub struct Hub {
    pub pool: Arc<Pool>,
    pub threads: Vec<Thread>,
    pub groups: thread_groups::GroupsFile,
    /// Agent teams, each with its room; saved one file per team in `~/.mirai/teams/`.
    pub teams: Vec<team::Team>,
    /// Project folder new threads open in.
    pub working_folder: String,
    pub recent_folders: Vec<String>,
    pub own_projects: Vec<String>,
    pub folded_projects: Vec<String>,
    pub archived_projects: Vec<String>,
    pub project_names: std::collections::BTreeMap<String, String>,
    pub workspaces: Vec<String>,
    pub project_workspaces: std::collections::BTreeMap<String, String>,
    /// Workspace shown in the sidebar; empty = all.
    pub workspace: String,
    /// Saved projects: folders and worker rules.
    pub projects: Vec<brain::Project>,
    /// Account new threads start on when none is named.
    pub default_agent: usize,
    /// Keep a spare session ready on the default account (Settings → Models & defaults).
    pub keep_agents_ready: bool,
    /// Accounts with "Keep warm": always running, never frozen, always a spare ready.
    pub keep_warm_accounts: Vec<String>,
    pub dark_theme: bool,
    /// Windows notifications when work finishes, fails or hits a limit.
    pub notifications: bool,
    /// Voice replies: speak a short line when a worker turn ends.
    pub speak_results: bool,
    pub kaggle_status: Option<agent::kaggle::KaggleStatus>,
    pub kaggle_checking: bool,
    /// Why the last Kaggle check failed; the last good `kaggle_status` stays beside it.
    pub kaggle_error: Option<String>,
    /// Unix seconds of the last good Kaggle check.
    pub kaggle_checked_at: Option<u64>,
    /// One-line message for the status bar (new accounts loaded, etc.).
    pub notice: Option<String>,
    /// Turns started per agent id today: (yyyy-mm-dd, count). Memory only.
    turns_today: HashMap<String, (String, u32)>,
    session_to_thread: HashMap<String, usize>,
    /// Updates for sessions not yet matched to a thread, with the time the first one arrived.
    early_updates: HashMap<String, (std::time::Instant, Vec<Value>)>,
    /// Reply text of hidden one-shot sessions, by session id.
    pub(crate) quiet_text: Arc<Mutex<HashMap<String, String>>>,
    /// Stop button signal for each running turn, by thread id.
    stop_signals: HashMap<String, Arc<tokio::sync::Notify>>,
    /// What to send once a message in flight was answered, by thread id.
    after_steer: HashMap<String, turns::AfterSteer>,
    /// Threads whose next prompt must carry the earlier chat (new session on an old thread).
    carry_pending: Vec<bool>,
    /// Threads whose session has not had a turn yet (project rules go into that first turn).
    fresh_session: Vec<bool>,
    /// One session opened ahead of time on the default agent, so a new thread starts instantly.
    spare: Option<(usize, String, SessionInfo)>,
    spare_opening: bool,
    /// Folder the ready agents keep spare sessions in: the last one a chat was started in.
    /// Opening or switching projects doesn't start agents; the first new chat there does.
    pub(crate) warm_folder: String,
    settings_loaded_at: Option<std::time::SystemTime>,
    last_save_at: std::cell::Cell<Option<std::time::Instant>>,
    save_pending: std::cell::Cell<bool>,
    /// Accounts switched off in agents.json and never started this run: (id, name, provider).
    pub(crate) hidden_accounts: Vec<(String, String, String)>,
    /// Last live-diff refresh per thread index.
    disk_diff_at: HashMap<usize, std::time::Instant>,
    /// Task chains still running (memory only).
    chains: Vec<chains::Chain>,
    /// Last text of each attached file per thread, so a re-attached file goes out as a diff.
    delta_tracker: context::DeltaTracker,
    /// The session each thread's tracked files were sent to; another session starts the tracking over.
    delta_sessions: HashMap<String, String>,
    /// Answer cache: the key of each thread's running first turn, saved when the turn ends well.
    pending_answer_keys: HashMap<String, String>,
    /// Threads whose next first message skips the cache lookup ("Run again").
    skip_cache_once: std::collections::HashSet<String>,
    /// Project checks per thread: fix rounds sent, running state and the failure waiting for a lesson.
    check_states: HashMap<String, project_checks::CheckState>,
    problems: project_problems::ProblemStore,
    /// Smart routing: where each routed large task stands (plan or build), by thread id. Memory only.
    routes: HashMap<String, routing::RoutePhase>,
    cross_provider_prompt: HashMap<String, usize>,
    /// Goes up only when something the window shows changed.
    revision: u64,
    revision_digest: u64,
    pr_watch: pr_watch::PrWatch,
    /// Last saved copy of each thread, reused while its fingerprint stays the same.
    saved_cache: std::cell::RefCell<HashMap<String, (u64, Arc<agent::thread::SavedThread>)>>,
    messages: mpsc::UnboundedSender<HubMessage>,
}

/// Default account when none was picked: OpenCode first (free models), never Kaggle
/// (Kaggle is only for when every other quota is used up).
fn first_choice_agent(pool: &Pool) -> usize {
    let agents = pool.all_agents();
    let position_of = |provider: &str| agents.iter().position(|slot| slot.spec.provider == provider);
    position_of("opencode")
        .or_else(|| agents.iter().position(|slot| slot.spec.provider != "kaggle"))
        .unwrap_or(0)
}

/// Thread history is copied and written at most this often; a request inside the gap waits for the next tick.
const SAVE_MIN_GAP: std::time::Duration = std::time::Duration::from_millis(1500);

fn settings_modified_at()-> Option<std::time::SystemTime> {
    std::fs::metadata(agent::settings::settings_path()).and_then(|metadata| metadata.modified()).ok()
}

impl Hub {
    /// `session/list` waits on the agent (it may have to start), so it runs off the hub loop.
    fn answer_stored_sessions(&self, agent_id: String, cwd: String, reply: Option<tokio::sync::oneshot::Sender<Value>>) {
        let Some(agent_index) = self.pool.index_of(&agent_id) else {
            if let Some(reply) = reply {
                let _ = reply.send(serde_json::json!({ "error": format!("no agent '{agent_id}'") }));
            }
            return;
        };
        let pool = self.pool.clone();
        tokio::spawn(async move {
            let listed = async { pool.wake(agent_index).await?.list_sessions(&cwd).await }.await;
            let answer = match listed {
                Ok(sessions) => serde_json::json!({
                    "sessions": sessions.iter().map(|session| serde_json::json!({
                        "sessionId": session.session_id, "title": session.title, "updatedAt": session.updated_at, "cwd": session.cwd,
                    })).collect::<Vec<_>>()
                }),
                Err(error) => serde_json::json!({ "error": error.to_string() }),
            };
            if let Some(reply) = reply {
                let _ = reply.send(answer);
            }
        });
    }

    /// A hidden session: ask once, collect the reply text from its updates, never show it as a thread.
    fn answer_one_shot(&self, agent_id: String, cwd: String, prompt: String, reply: Option<tokio::sync::oneshot::Sender<Value>>) {
        let Some(agent_index) = self.pool.index_of(&agent_id) else {
            if let Some(reply) = reply {
                let _ = reply.send(serde_json::json!({ "error": format!("no agent '{agent_id}'") }));
            }
            return;
        };
        let pool = self.pool.clone();
        let quiet_text = self.quiet_text.clone();
        tokio::spawn(async move {
            let asked = async {
                let (connection, session) = pool.new_quiet_session(agent_index, &cwd).await?;
                quiet_text.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).insert(session.session_id.clone(), String::new());
                let stopped = connection.prompt(&session.session_id, agent::acp::TurnInput::text(&prompt)).await;
                let text = quiet_text.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).remove(&session.session_id).unwrap_or_default();
                stopped?;
                anyhow::Ok(text)
            }
            .await;
            let answer = match asked {
                Ok(text) if !text.trim().is_empty() => serde_json::json!({ "text": text.trim() }),
                Ok(_) => serde_json::json!({ "error": "the account gave an empty answer" }),
                Err(error) => serde_json::json!({ "error": error.to_string() }),
            };
            if let Some(reply) = reply {
                let _ = reply.send(answer);
            }
        });
    }

    pub fn new(pool: Arc<Pool>, messages: mpsc::UnboundedSender<HubMessage>, working_folder: String) -> Self {
        let mut threads: Vec<Thread> = store::load()
            .into_iter()
            .filter_map(|saved| {
                let agent_index = pool.all_agents().iter().position(|slot| slot.spec.id == saved.agent_id)?;
                let mut thread = Thread::from_saved(saved, agent_index);
                Hub::prefill_models_from_cache(&mut thread, &pool.agent(agent_index).spec.id);
                Some(thread)
            })
            .collect();
        let groups = thread_groups::load(&thread_groups::default_path());
        for thread in &mut threads {
            if thread.group_id.as_ref().is_some_and(|group_id| groups.project_of(group_id).is_none()) {
                thread.group_id = None;
            }
        }
        plan_mode::prepare_loaded_threads(&mut threads);
        let carry_pending = vec![true; threads.len()];
        let preferences = store::load_preferences();
        let default_agent = pool.index_of(&preferences.default_agent).unwrap_or_else(|| first_choice_agent(&pool));
        let mut hub = Self {
            pool,
            threads,
            groups,
            teams: teams::load_all(),
            working_folder: preferences
                .recent_folders
                .first()
                .filter(|folder| std::path::Path::new(folder.as_str()).is_dir())
                .cloned()
                .unwrap_or(working_folder),
            recent_folders: preferences.recent_folders.clone(),
            own_projects: preferences.own_projects.clone(),
            folded_projects: preferences.folded_projects.clone(),
            archived_projects: preferences.archived_projects.clone(),
            project_names: preferences.project_names.clone(),
            workspace: Some(preferences.workspace.clone()).filter(|name| preferences.workspaces.contains(name)).unwrap_or_default(),
            workspaces: preferences.workspaces.clone(),
            project_workspaces: preferences.project_workspaces.clone(),
            projects: brain::saved_projects(),
            default_agent,
            keep_agents_ready: !preferences.keep_agents_ready_off,
            keep_warm_accounts: preferences.keep_warm_accounts.clone(),
            dark_theme: preferences.theme != "light",
            notifications: !preferences.notifications_off,
            speak_results: preferences.speak_results,
            kaggle_status: None,
            kaggle_checking: false,
            kaggle_error: None,
            kaggle_checked_at: None,
            notice: None,
            turns_today: HashMap::new(),
            session_to_thread: HashMap::new(),
            after_steer: HashMap::new(),
            early_updates: HashMap::new(),
            quiet_text: Arc::new(Mutex::new(HashMap::new())),
            stop_signals: HashMap::new(),
            fresh_session: vec![false; carry_pending.len()],
            carry_pending,
            spare: None,
            spare_opening: false,
            warm_folder: String::new(),
            settings_loaded_at: settings_modified_at(),
            last_save_at: Default::default(),
            save_pending: Default::default(),
            hidden_accounts: agent::settings::hidden_agents(),
            disk_diff_at: HashMap::new(),
            chains: chains_store::after_restart(chains_store::load(&chains_store::default_path())),
            delta_tracker: context::DeltaTracker::default(),
            delta_sessions: HashMap::new(),
            pending_answer_keys: HashMap::new(),
            skip_cache_once: Default::default(),
            check_states: HashMap::new(),
            problems: project_problems::ProblemStore::default(),
            routes: HashMap::new(),
            cross_provider_prompt: HashMap::new(),
            revision: 0,
            revision_digest: 0,
            pr_watch: Default::default(),
            saved_cache: Default::default(),
            messages,
        };
        hub.revision_digest = revision::visible_digest(&hub);
        hub
    }

    /// The UI revision: moves only when something the window shows changed.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Recomputes the visible digest and moves `revision` when it differs.
    pub fn refresh_revision(&mut self) {
        let digest = revision::visible_digest(self);
        if digest != self.revision_digest {
            self.revision_digest = digest;
            self.revision = self.revision.wrapping_add(1);
        }
    }

    /// Snapshots the threads under the lock, writes them on a background thread so the window never waits for the disk.
    /// A newer snapshot is never overwritten by an older one.
    /// Writes at most once per `SAVE_MIN_GAP`: a request inside the gap is kept and written by the next tick.
    pub fn save(&self) {
        if self.last_save_at.get().is_some_and(|saved_at| saved_at.elapsed() < SAVE_MIN_GAP) {
            self.save_pending.set(true);
            return;
        }
        self.save_now();
    }

    fn save_now(&self) {
        self.save_pending.set(false);
        self.last_save_at.set(Some(std::time::Instant::now()));
        let started = std::time::Instant::now();
        drop(self.save_in_background());
        eprintln!("[perf] hub save snapshot took {:?} under the lock ({} threads)", started.elapsed(), self.threads.len());
    }

    fn save_if_pending(&self) {
        if self.save_pending.get() && self.last_save_at.get().is_none_or(|saved_at| saved_at.elapsed() >= SAVE_MIN_GAP) {
            self.save_now();
        }
    }

    /// Like `save`, for shutdown: the caller waits on the returned handle.
    pub fn save_in_background(&self) -> std::thread::JoinHandle<()> {
        static NEXT_SNAPSHOT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        static LAST_WRITTEN: std::sync::Mutex<u64> = std::sync::Mutex::new(0);
        // An empty pool means agents failed to load; saving then would erase every thread. Skip it.
        if self.pool.agent_count() == 0 {
            return std::thread::spawn(|| {});
        }
        let saved = self.shared_saved_threads();
        let snapshot = NEXT_SNAPSHOT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        std::thread::spawn(move || {
            let mut last_written = LAST_WRITTEN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            if snapshot > *last_written {
                let _ = store::save_shared(&saved);
                *last_written = snapshot;
            }
        })
    }

    /// Clones only the threads changed since the last save; the rest share the saved copy behind an `Arc`.
    fn shared_saved_threads(&self) -> Vec<Arc<agent::thread::SavedThread>> {
        let mut cache = self.saved_cache.borrow_mut();
        let mut kept = HashMap::with_capacity(self.threads.len());
        let mut saved = Vec::with_capacity(self.threads.len());
        for thread in &self.threads {
            let agent_id = &self.pool.agent(thread.agent_index).spec.id;
            let fingerprint = revision::save_fingerprint(thread, agent_id);
            let shared = match cache.remove(&thread.id) {
                Some((known, copy)) if known == fingerprint => copy,
                _ => Arc::new(thread.to_saved(agent_id)),
            };
            kept.insert(thread.id.clone(), (fingerprint, shared.clone()));
            saved.push(shared);
        }
        *cache = kept;
        saved
    }

    fn save_preferences(&self) {
        let mut preferences = store::load_preferences();
        preferences.theme = if self.dark_theme { "dark".into() } else { "light".into() };
        preferences.recent_folders = self.recent_folders.clone();
        preferences.own_projects = self.own_projects.clone();
        preferences.folded_projects = self.folded_projects.clone();
        preferences.archived_projects = self.archived_projects.clone();
        preferences.project_names = self.project_names.clone();
        preferences.workspaces = self.workspaces.clone();
        preferences.project_workspaces = self.project_workspaces.clone();
        preferences.workspace = self.workspace.clone();
        if self.default_agent < self.pool.agent_count() {
            preferences.default_agent = self.pool.agent(self.default_agent).spec.id.clone();
        }
        preferences.keep_agents_ready_off = !self.keep_agents_ready;
        preferences.keep_warm_accounts = self.keep_warm_accounts.clone();
        preferences.notifications_off = !self.notifications;
        preferences.speak_results = self.speak_results;
        store::save_preferences(&preferences);
    }

    pub fn thread_index_of(&self, thread_id: &str) -> Option<usize> {
        self.threads.iter().position(|thread| thread.id == thread_id)
    }

    pub fn groups_for(&self, project: &str) -> Vec<thread_groups::ThreadGroup> {
        self.groups.in_project(project)
    }

    pub fn recent_threads(&self) -> Vec<String> {
        self.groups.recent.clone()
    }

    pub fn thread(&self, thread_id: &str) -> Option<&Thread> {
        self.threads.iter().find(|thread| thread.id == thread_id)
    }

    pub fn agent_name(&self, agent_index: usize) -> String {
        self.pool.agent(agent_index).spec.display_name.clone()
    }

    /// Called every half second: retry queued sessions, warn on stuck turns, ping limits.
    /// No session is opened ahead of time: a session's Mirai links carry its thread id.
    pub fn on_tick(&mut self) {
        self.save_if_pending();
        self.prune_early_updates();
        let today = crate::turns::today();
        self.turns_today.retain(|agent_id, (day, _)| *day == today && self.pool.index_of(agent_id).is_some());
        let active_ids: std::collections::HashSet<&str> = self.threads.iter().map(|thread| thread.id.as_str()).collect();
        agent::checkpoints::prune_absent_threads(&active_ids);
        for thread_index in 0..self.threads.len() {
            if self.threads[thread_index].queued_prompt.is_some() {
                self.open_session(thread_index);
            }
        }
        self.sync_live_inboxes();
        self.check_team_conflicts();
        self.poll_pr_statuses();
        self.refresh_warm_agents();
        self.warn_stalled_threads();
        self.stop_silent_turns();
        self.ping_limited_accounts();
        self.load_new_accounts();
        self.refresh_revision();
    }

    /// Tells the pool which accounts keep a spare session, for the folder of the last chat started. Cheap when nothing changed.
    fn refresh_warm_agents(&mut self) {
        let mut wanted = Vec::new();
        let folder = if std::path::Path::new(&self.warm_folder).is_dir() { self.warm_folder.clone() } else { String::new() };
        if self.keep_agents_ready && !folder.is_empty() {
            let default_agent = self.default_agent;
            if default_agent < self.pool.agent_count() && !self.pool.is_limited(default_agent) {
                wanted.push(default_agent);
            }
        }
        let kept_warm: Vec<usize> = self.keep_warm_accounts.iter().filter_map(|agent_id| self.pool.index_of(agent_id)).collect();
        self.pool.set_kept_warm(kept_warm.clone());
        for agent_index in kept_warm {
            if !wanted.contains(&agent_index) {
                wanted.push(agent_index);
            }
        }
        self.pool.set_warm(wanted, folder);
    }

    /// Accounts added to agents.json while Mirai runs start right away.
    fn load_new_accounts(&mut self) {
        let modified_at = settings_modified_at();
        if modified_at == self.settings_loaded_at {
            return;
        }
        self.settings_loaded_at = modified_at;
        let Ok(specs) = agent::settings::load_agents() else { return };
        let hidden = agent::settings::hidden_agents();
        let mut added = Vec::new();
        for spec in specs {
            match self.pool.index_of(&spec.id) {
                Some(agent_index) => self.pool.set_hidden(agent_index, false),
                None => {
                    added.push(spec.id.clone());
                    self.pool.add_agent(spec);
                }
            }
        }
        for (agent_id, _, _) in &hidden {
            if let Some(agent_index) = self.pool.index_of(agent_id) {
                self.pool.set_hidden(agent_index, true);
            }
        }
        self.hidden_accounts = hidden.into_iter().filter(|(agent_id, _, _)| self.pool.index_of(agent_id).is_none()).collect();
        if !added.is_empty() {
            self.notice = Some(format!("new accounts: {}", added.join(", ")));
        }
    }

    pub fn on_message(&mut self, message: HubMessage) {
        match message {
            HubMessage::SessionOpened { thread_index, agent_index, info } => self.on_session_opened(thread_index, agent_index, info),
            HubMessage::SpareOpened { agent_index, cwd, info } => {
                self.spare_opening = false;
                self.spare = info.map(|info| (agent_index, cwd, info));
            }
            HubMessage::SessionFailed { thread_index, error } => self.on_session_failed(thread_index, error),
            HubMessage::ModelChanged { thread_index, session_id, model } => self.on_model_changed(thread_index, session_id, model),
            HubMessage::Steered { thread_id, generation, text } => self.on_steered(&thread_id, generation, text),
            HubMessage::SteerFailed { thread_id, generation, text } => self.on_steer_failed(&thread_id, generation, text),
            HubMessage::TurnDone { thread_index, generation, failure } => self.on_turn_done(thread_index, generation, failure),
            HubMessage::ProjectChecksDone { thread_id, outcomes, problems } => {
                if let Some(thread) = self.thread(&thread_id) {
                    let project = self.lessons_root(&thread.cwd);
                    // An "always" check reports no files: its rows replace all of that check's rows.
                    for (name, files, rows) in problems {
                        let only = (!files.is_empty()).then_some(files.as_slice());
                        self.problems.replace_check(&project, &name, only, rows);
                    }
                }
                self.on_project_checks_done(&thread_id, outcomes)
            }
            HubMessage::ProjectRunDone { project, outcomes } => self.on_project_run_done(&project, outcomes),
            HubMessage::DiskDiffs { thread_index, changes } => self.on_disk_diffs(thread_index, changes),
            HubMessage::PrStatusRead { thread_id, status } => self.on_pr_status_read(thread_id, status),
            HubMessage::PrFixesReady { thread_id, prompt } => self.on_pr_fixes_ready(thread_id, prompt),
            HubMessage::KaggleChecked { status } => {
                self.kaggle_checking = false;
                match status {
                    Ok(status) if status.with_key.is_none() => self.kaggle_error = Some("no answer within the time limit".into()),
                    Ok(status) => {
                        self.kaggle_status = Some(status);
                        self.kaggle_error = None;
                        self.kaggle_checked_at = Some(agent::quota::now_seconds());
                    }
                    Err(error) => self.kaggle_error = Some(error),
                }
            }
            HubMessage::LimitPinged { agent_index, back } => {
                if back {
                    self.pool.clear_limit(agent_index);
                }
            }
            HubMessage::Call { call: HubCall::StoredSessions { agent_id, cwd }, reply } => self.answer_stored_sessions(agent_id, cwd, reply),
            HubMessage::Call { call: HubCall::OneShot { agent_id, cwd, prompt }, reply } => self.answer_one_shot(agent_id, cwd, prompt, reply),
            HubMessage::Call { call: HubCall::ListMcpTools { server }, reply } => {
                tokio::spawn(async move {
                    let answer = match agent::mcp_router::refresh_tools(&server).await {
                        Ok(()) => serde_json::json!({ "listed": server }),
                        Err(problem) => serde_json::json!({ "error": problem.to_string() }),
                    };
                    if let Some(reply) = reply {
                        let _ = reply.send(answer);
                    }
                });
            }
            HubMessage::Call { call, reply } => {
                let answer = self.call(call);
                if let Some(reply) = reply {
                    let _ = reply.send(answer);
                }
            }
        }
    }
}

#[cfg(test)]
mod revision_tests {
    use super::*;

    fn quiet_hub() -> Hub {
        let (pool_events, _pool_events_reader) = tokio::sync::mpsc::unbounded_channel();
        let pool = agent::pool::Pool::new(Vec::new(), pool_events);
        let (messages, _messages_reader) = tokio::sync::mpsc::unbounded_channel();
        Hub::new(pool, messages, String::new())
    }

    #[test]
    fn idle_tick_keeps_revision_and_thread_changes_move_it() {
        let mut hub = quiet_hub();
        let before = hub.revision();
        hub.on_tick();
        assert_eq!(hub.revision(), before);

        hub.threads.push(agent::thread::Thread::new(0, String::new()));
        hub.refresh_revision();
        let after_add = hub.revision();
        assert!(after_add > before);

        hub.on_tick();
        assert_eq!(hub.revision(), after_add);

        hub.threads[0].title = "Renamed".into();
        hub.refresh_revision();
        let after_rename = hub.revision();
        assert!(after_rename > after_add);

        hub.threads[0].items.push(agent::thread::ChatItem::Agent("Hi".into()));
        hub.refresh_revision();
        let with_item = hub.revision();
        assert!(with_item > after_rename);

        if let agent::thread::ChatItem::Agent(text) = &mut hub.threads[0].items[0] {
            text.push_str(" there");
        }
        hub.refresh_revision();
        assert!(hub.revision() > with_item);
    }

    #[test]
    fn remove_thread_at_clears_every_thread_map() {
        let mut hub = quiet_hub();
        let mut removed = agent::thread::Thread::new(0, String::new());
        removed.id = "removed".into();
        removed.session_id = Some("session-removed".into());
        hub.threads.push(removed);
        let mut kept = agent::thread::Thread::new(0, String::new());
        kept.id = "kept".into();
        kept.session_id = Some("session-kept".into());
        hub.threads.push(kept);
        hub.carry_pending = vec![true, true];
        hub.fresh_session = vec![true, true];
        hub.disk_diff_at.insert(0, std::time::Instant::now());
        hub.disk_diff_at.insert(1, std::time::Instant::now());
        hub.session_to_thread.insert("session-removed".into(), 0);
        hub.session_to_thread.insert("session-kept".into(), 1);
        hub.quiet_text.lock().unwrap().insert("session-removed".into(), "hidden".into());
        hub.stop_signals.insert("removed".into(), Arc::new(tokio::sync::Notify::new()));
        hub.delta_sessions.insert("removed".into(), "session-removed".into());
        hub.pending_answer_keys.insert("removed".into(), "key".into());
        hub.skip_cache_once.insert("removed".into());
        hub.check_states.insert("removed".into(), Default::default());
        hub.routes.insert("removed".into(), routing::RoutePhase::Building { reviewer_id: None });
        let saved: Arc<agent::thread::SavedThread> = Arc::new(
            serde_json::from_str(r#"{"title":"x","agent_id":"a","cwd":"c","items":[],"turns":0,"tool_calls":0,"files_touched":[]}"#).unwrap(),
        );
        hub.saved_cache.borrow_mut().insert("removed".into(), (0, saved));

        hub.delete_thread(0).unwrap();

        assert_eq!(hub.threads.len(), 1);
        assert_eq!(hub.threads[0].id, "kept");
        assert!(hub.carry_pending[0]);
        assert!(hub.fresh_session[0]);
        assert!(hub.disk_diff_at.contains_key(&0));
        assert!(!hub.disk_diff_at.contains_key(&1));
        assert_eq!(hub.session_to_thread.get("session-kept"), Some(&0));
        assert!(!hub.session_to_thread.contains_key("session-removed"));
        assert!(hub.quiet_text.lock().unwrap().is_empty());
        assert!(!hub.stop_signals.contains_key("removed"));
        assert!(!hub.delta_sessions.contains_key("removed"));
        assert!(!hub.pending_answer_keys.contains_key("removed"));
        assert!(!hub.skip_cache_once.contains("removed"));
        assert!(!hub.check_states.contains_key("removed"));
        assert!(!hub.routes.contains_key("removed"));
        assert!(!hub.saved_cache.borrow().contains_key("removed"));
    }
}
