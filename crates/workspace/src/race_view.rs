//! A running race and its results: one card per candidate with time, tokens, cost, checks and diff stat.
//! "Use this" merges that candidate's branch into the project; "Discard all" throws every worktree away.
//! The agents run as normal threads whose folder is the candidate's worktree, so Phase 4 checks run there too.

use agent::thread::{Thread, ThreadState};
use git_panel::race_git::{self, FileStat};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, h_flex, v_flex};
use gpui_kit::*;
use hub::{HubCall, HubHandle};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use ui::kit::tokens;

use crate::MiraiWindow;
use crate::diff_view::{DiffView, open_diff_dialog};
use crate::race_store::{self, SavedCandidate, SavedRace};

const POLL_EVERY: Duration = Duration::from_secs(2);
/// A thread must look finished this many polls in a row, so the gap between a turn and its checks is not mistaken for the end.
const QUIET_POLLS: u32 = 2;
const MAX_FILES_IN_MENU: usize = 30;
const STOP_GRACE: Duration = Duration::from_millis(1500);

#[derive(Clone, Default)]
struct Summary {
    model: String,
    seconds: u64,
    tokens: Option<u64>,
    cost: Option<String>,
    checks: Vec<(String, bool)>,
    thread_failed: bool,
}

enum Phase {
    Preparing,
    Working,
    Collecting,
    Done { files: Vec<FileStat>, summary: Summary },
    Failed(String),
}

struct Candidate {
    number: usize,
    agent_id: String,
    agent_name: String,
    /// Model picked in the race setup; empty = the account's default.
    model: String,
    folder: PathBuf,
    branch: String,
    thread_id: Option<String>,
    started: Option<Instant>,
    settled_at: Option<Instant>,
    quiet_polls: u32,
    phase: Phase,
}

pub(crate) struct RaceView {
    hub: HubHandle,
    mirai: WeakEntity<MiraiWindow>,
    race_id: String,
    project: PathBuf,
    base: String,
    prompt: String,
    todo_id: Option<u64>,
    candidates: Vec<Candidate>,
    notice: Option<String>,
    busy: bool,
    scroll: ScrollHandle,
    _poll: Task<()>,
}

// ---------- plain helpers ----------

/// A turn is over for good: it ran at least once, nothing runs, no checks wait, no message waits to be sent.
fn thread_is_settled(turns: usize, running: bool, checks_pending: bool, message_waiting: bool) -> bool {
    turns > 0 && !running && !checks_pending && !message_waiting
}

fn format_duration(seconds: u64) -> String {
    if seconds < 60 { format!("{seconds}s") } else { format!("{}m {:02}s", seconds / 60, seconds % 60) }
}

fn format_tokens(tokens: u64) -> String {
    if tokens < 1000 { format!("{tokens} tokens") } else { format!("{:.1}k tokens", tokens as f64 / 1000.0) }
}

fn total_tokens(input: Option<u64>, output: Option<u64>) -> Option<u64> {
    (input.is_some() || output.is_some()).then(|| input.unwrap_or(0) + output.unwrap_or(0))
}

fn metrics_line(summary: &Summary) -> String {
    let mut parts = vec![format_duration(summary.seconds)];
    parts.extend(summary.tokens.map(format_tokens));
    parts.extend(summary.cost.clone().filter(|cost| !cost.is_empty()));
    parts.extend(Some(summary.model.clone()).filter(|model| !model.is_empty()));
    parts.join(" \u{b7} ")
}

fn stats_line(files: &[FileStat]) -> String {
    if files.is_empty() {
        return "No changes".to_string();
    }
    let added: u32 = files.iter().map(|file| file.added).sum();
    let removed: u32 = files.iter().map(|file| file.removed).sum();
    format!("{} file{} +{added} -{removed}", files.len(), if files.len() == 1 { "" } else { "s" })
}

fn checks_line(checks: &[(String, bool)]) -> String {
    if checks.is_empty() { "No checks ran".to_string() } else { agent::orchestration::checks_line_text(checks, &[]) }
}

fn task_prompt(prompt: &str, folder: &Path) -> String {
    format!(
        "{}\n\nThis is a race: other agents get the same task in their own copies. You work in this isolated git worktree: {}. Change files only inside it. Do not commit, push or switch branches. Finish the whole task, then stop.",
        prompt.trim_end(),
        folder.display()
    )
}

fn first_line(text: &str) -> String {
    text.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or_default().chars().take(80).collect()
}

fn summary_of(thread: &Thread, started: Option<Instant>, settled_at: Option<Instant>) -> Summary {
    let seconds = match (started, settled_at) {
        (Some(started), Some(settled_at)) => settled_at.saturating_duration_since(started).as_secs(),
        _ => 0,
    };
    Summary {
        model: thread.model.clone().or_else(|| thread.wanted_model.clone()).unwrap_or_default(),
        seconds,
        tokens: thread.usage.as_ref().and_then(|usage| total_tokens(usage.input_tokens, usage.output_tokens)),
        cost: thread.context.cost.clone(),
        checks: thread.checks.iter().map(|outcome| (outcome.name.clone(), outcome.ok)).collect(),
        thread_failed: thread.state == ThreadState::Failed,
    }
}

type PreparedWorktrees = (String, Vec<Result<PathBuf, String>>);

fn prepare_worktrees(project: &Path, race_id: &str, count: usize) -> Result<PreparedWorktrees, String> {
    let base = race_git::head_commit(project)?;
    Ok((base, (1..=count).map(|number| race_git::add_candidate(project, race_id, number)).collect()))
}

fn collect_candidate(project: &Path, base: &str, candidate_folder: &Path, branch: &str, number: usize) -> Result<Vec<FileStat>, String> {
    race_git::commit_all(candidate_folder, &format!("Mirai race candidate {number}"))?;
    race_git::changed_files(project, base, branch)
}

// ---------- the view ----------

impl RaceView {
    pub(crate) fn new(hub: HubHandle, mirai: WeakEntity<MiraiWindow>, project: String, prompt: String, todo_id: Option<u64>, accounts: Vec<(String, String, String)>, cx: &mut Context<Self>) -> Self {
        let race_id = race_git::new_race_id();
        let candidates = accounts
            .into_iter()
            .enumerate()
            .map(|(position, (agent_id, agent_name, model))| Candidate {
                number: position + 1,
                agent_id,
                agent_name,
                model,
                folder: PathBuf::new(),
                branch: race_git::candidate_branch(&race_id, position + 1),
                thread_id: None,
                started: None,
                settled_at: None,
                quiet_polls: 0,
                phase: Phase::Preparing,
            })
            .collect();
        let mut view = Self::assemble(hub, mirai, race_id, PathBuf::from(project), String::new(), prompt, todo_id, candidates, cx);
        view.prepare(cx);
        view
    }

    /// A race saved before a restart. Candidates whose thread is still known are watched again; the others are collected as they are.
    pub(crate) fn restore(hub: HubHandle, mirai: WeakEntity<MiraiWindow>, saved: SavedRace, cx: &mut Context<Self>) -> Self {
        let candidates = saved
            .candidates
            .into_iter()
            .map(|candidate| {
                let folder = PathBuf::from(&candidate.folder);
                let phase = match (folder.is_dir(), candidate.thread_id.is_some()) {
                    (false, _) => Phase::Failed("its worktree is gone".into()),
                    (true, false) => Phase::Failed("no agent had started".into()),
                    (true, true) => Phase::Working,
                };
                Candidate {
                    number: candidate.number,
                    agent_id: candidate.agent_id,
                    agent_name: candidate.agent_name,
                    model: candidate.model,
                    folder,
                    branch: candidate.branch,
                    thread_id: candidate.thread_id,
                    started: None,
                    settled_at: None,
                    quiet_polls: 0,
                    phase,
                }
            })
            .collect();
        Self::assemble(hub, mirai, saved.id, PathBuf::from(saved.project), saved.base, saved.prompt, saved.todo_id, candidates, cx)
    }

    fn assemble(hub: HubHandle, mirai: WeakEntity<MiraiWindow>, race_id: String, project: PathBuf, base: String, prompt: String, todo_id: Option<u64>, candidates: Vec<Candidate>, cx: &mut Context<Self>) -> Self {
        let mut view = Self { hub, mirai, race_id, project, base, prompt, todo_id, candidates, notice: None, busy: false, scroll: ScrollHandle::new(), _poll: Task::ready(()) };
        view._poll = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL_EVERY).await;
                match this.update(cx, |this, cx| this.poll(cx)) {
                    Ok(false) => {}
                    _ => break,
                }
            }
        });
        view
    }

    fn save(&self) {
        let candidates = self
            .candidates
            .iter()
            .filter(|candidate| !candidate.folder.as_os_str().is_empty())
            .map(|candidate| SavedCandidate {
                number: candidate.number,
                agent_id: candidate.agent_id.clone(),
                agent_name: candidate.agent_name.clone(),
                model: candidate.model.clone(),
                thread_id: candidate.thread_id.clone(),
                branch: candidate.branch.clone(),
                folder: candidate.folder.to_string_lossy().into_owned(),
            })
            .collect();
        race_store::upsert(SavedRace { id: self.race_id.clone(), project: self.project.to_string_lossy().into_owned(), base: self.base.clone(), prompt: self.prompt.clone(), todo_id: self.todo_id, candidates });
    }

    pub(crate) fn race_id(&self) -> &str {
        &self.race_id
    }

    pub(crate) fn todo_id(&self) -> Option<u64> {
        self.todo_id
    }

    pub(crate) fn subtitle(&self) -> String {
        format!("{} agents \u{b7} {}", self.candidates.len(), first_line(&self.prompt))
    }

}

mod run;
mod pick;
mod footer;
pub(crate) use footer::*;
#[cfg(test)]
mod tests;
