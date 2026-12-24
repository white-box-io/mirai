//! One conversation with one agent session, and everything we learn about it.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::time::{Duration, Instant};

pub mod pr_link;
pub use pr_link::PrLink;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ChatItem {
    User(String),
    Agent(String),
    Thought(String),
    Tool { id: String, title: String, kind: String, status: String, #[serde(default)] details: ToolDetails },
    Note(String),
    Error(String),
    /// The summary of a compaction in an older version; still shown folded.
    Compacted(String),
    /// The step plan the strong account wrote for a large task (smart routing); shown folded.
    Plan(String),
    /// An answer taken from the answer cache instead of the agent. `saved_at` is unix seconds.
    Cached { text: String, saved_at: u64 },
    /// The project checks that ran after a turn: (name, passed), and notes about checks skipped (like "php not installed").
    Checks { results: Vec<(String, bool)>, #[serde(default)] skipped: Vec<String> },
}

/// "6:21 PM" today, "28 Nov, 6:21 PM" before, for a time in unix seconds.
pub fn time_label(unix_seconds: u64) -> Option<String> {
    use chrono::{Local, TimeZone as _};
    let time = Local.timestamp_opt(unix_seconds as i64, 0).single()?;
    let format = if time.date_naive() == Local::now().date_naive() { "%-I:%M %p" } else { "%-d %b, %-I:%M %p" };
    Some(time.format(format).to_string())
}

/// Shown as your message when the real first message of a compacted session is the summary.
pub const COMPACTED_USER_LABEL: &str = "Continue after compaction";

/// `<YYYY-MM-DD>-<slug of label>-<thread id>.md`; just the thread id when the label has no letters or digits.
pub fn session_file_name(label: &str, thread_id: &str) -> String {
    const SLUG_CHARS: usize = 40;
    let dashed: String = label.to_lowercase().chars().map(|letter| if letter.is_ascii_alphanumeric() { letter } else { '-' }).collect();
    let words: Vec<&str> = dashed.split('-').filter(|word| !word.is_empty()).collect();
    let slug: String = words.join("-").chars().take(SLUG_CHARS).collect();
    let slug = slug.trim_end_matches('-');
    let name = if slug.is_empty() { thread_id.to_string() } else { format!("{slug}-{thread_id}") };
    format!("{}-{name}.md", chrono::Local::now().format("%Y-%m-%d"))
}

/// One message offered to the running turn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveItem {
    pub text: String,
    /// A team room post or wake; false for something the user typed.
    pub from_team: bool,
    /// Written to the session's inbox file, so a missing file means it was picked up.
    pub in_file: bool,
    pub steer: SteerState,
    /// "Send now": the turn is stopped softly when the agent does not take it.
    pub urgent: bool,
}

impl LiveItem {
    pub fn new(text: impl Into<String>, from_team: bool) -> Self {
        Self { text: text.into(), from_team, in_file: false, steer: SteerState::Untried, urgent: false }
    }

    pub fn is_sending(&self) -> bool {
        self.steer == SteerState::Sending
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SteerState {
    Untried,
    /// Asked the agent; no answer yet. Nothing else may deliver it meanwhile.
    Sending,
    Refused,
}

/// Where a worker's finished work stands with the reviewer (Claude or you).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Review {
    /// Nothing to review (no file changes yet, or still running).
    #[default]
    None,
    /// Finished with file changes; waiting for a look.
    Waiting,
    /// The parent thread (or you) read the result or diff.
    Approved,
    /// A fix was sent back; the thread is working on it.
    FixSent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThreadState {
    Idle,
    Running,
    Failed,
}

#[derive(Debug, Clone, Default)]
pub struct ContextUsage {
    pub used_tokens: Option<u64>,
    pub window_tokens: Option<u64>,
    pub cost: Option<String>,
}

pub struct Thread {
    /// Files the agent read in the current turn; runtime only, never saved.
    pub(crate) turn_reads: ReadStats,
    /// Pull request opened from this thread's branch, watched for checks and reviews.
    pub pr: Option<PrLink>,
    pub review_notes: Vec<crate::review_notes::ReviewNote>,
    /// Stable id for outside callers (MCP), unlike the list position.
    pub id: String,
    pub title: String,
    pub agent_index: usize,
    pub session_id: Option<String>,
    /// Model the session is using now.
    pub model: Option<String>,
    /// Model the user picked; applied before the next turn if different.
    pub wanted_model: Option<String>,
    /// (id, name) the agent offers.
    pub models: Vec<(String, String)>,
    /// (model id, one-line description) when the agent gives one.
    pub model_notes: Vec<(String, String)>,
    /// Set when the agent changes models through a config option (OpenCode).
    pub model_config_id: Option<String>,
    /// Thinking levels the agent offers, the one in use, and the one picked.
    pub efforts: Vec<String>,
    pub effort: Option<String>,
    pub wanted_effort: Option<String>,
    pub effort_config_id: Option<String>,
    /// True while a session is being opened, so a second one is not.
    pub session_opening: bool,
    /// Why the last session open failed; cleared when a new open starts.
    pub session_error: Option<String>,
    /// A message typed before the session was ready.
    pub queued_prompt: Option<String>,
    /// Messages sent while a turn ran; joined into one and sent when it ends.
    pub follow_ups: Vec<String>,
    /// The follow-ups also offered to the running turn (the others wait for its end). Not saved.
    pub live_inbox: Vec<LiveItem>,
    /// Item indexes of your messages that joined a running turn.
    pub steered: BTreeSet<usize>,
    /// The running turn is being stopped softly, to send the live messages. Not saved.
    pub steering: bool,
    /// When each of your messages was sent: item index -> unix seconds.
    pub sent_at: std::collections::BTreeMap<usize, u64>,
    pub cwd: String,
    pub items: Vec<ChatItem>,
    pub state: ThreadState,
    pub turn_started: Option<Instant>,
    /// Wall clock of the turn start and its first chat item, to find files written by shell commands.
    turn_started_at: Option<std::time::SystemTime>,
    turn_first_item: usize,
    pub last_turn: Option<Duration>,
    pub first_reply: Option<Duration>,
    pub tool_calls: usize,
    pub files_touched: BTreeSet<String>,
    /// Files the agent's edit tool calls named in the current turn (normalized), in order. Not saved.
    pub turn_edited: Vec<String>,
    /// Line diffs of every file edited in this thread.
    pub changes: Vec<crate::changes::FileChange>,
    /// The agent's current step list: (step, status pending|in_progress|completed).
    pub plan: Vec<(String, String)>,
    diffed_tool_calls: std::collections::HashSet<String>,
    pub context: ContextUsage,
    pub turns: usize,
    pub scroll_from_bottom: u16,
    /// Hidden from the thread list (still found by search).
    pub archived: bool,
    /// Kept at the top of its project in every window.
    pub pinned: bool,
    pub group_id: Option<String>,
    /// Turns it had when you last had it open; None = never seen, counts as read.
    pub seen_turns: Option<usize>,
    /// Files or folders this worker may change (from MCP `owns`); empty = no rule.
    pub owned_files: Vec<String>,
    /// Project checks that ran after the last turn.
    pub checks: Vec<office::checks::CheckOutcome>,
    pub checks_pending: bool,
    /// Last time the agent sent anything; used to spot stuck turns.
    pub last_activity: Instant,
    /// Wall clock of the last activity: saved, and shown as the thread's age.
    pub last_active_at: std::time::SystemTime,
    pub stall_warned: bool,
    /// Counts started turns, so the end of a turn you stopped cannot touch the next one. Not saved.
    pub turn_generation: u64,
    pub review: Review,
    /// Smart routing for this thread: Some(true/false) overrides the Settings switch; None follows it.
    pub route_override: Option<bool>,
    /// The thread that started this one through MCP; None when you started it.
    pub parent_thread_id: Option<String>,
    /// Started by `task_start`/`task_batch`, also from an outside MCP client with no calling thread:
    /// a worker (full access, no approval prompts, no admin tools) even without a parent thread.
    pub started_by_task: bool,
    /// A stored session to reopen with `session/load` instead of starting a new one.
    pub load_session_id: Option<String>,
    /// File name in `<project>/_Memory/session/` where the agent keeps a running summary of this thread.
    pub session_file: Option<String>,
    /// A file the agent reads first, with the first message of a thread continued from it. Cleared once sent.
    pub continue_from_file: Option<String>,
    /// The agent's display name, shown next to its live edits. Not saved.
    pub agent_label: String,
    // ── Session fields the agent reports (not persisted) ───────────────
    /// Slash commands the agent offers.
    pub commands: Vec<crate::acp::SlashCommand>,
    /// Session modes the agent offers.
    pub modes: Vec<crate::acp::SessionMode>,
    /// Current mode id.
    pub current_mode: Option<String>,
    /// Config option id used to change modes (OpenCode-style agents).
    pub mode_config_id: Option<String>,
    /// What the agent may do without asking you.
    pub access: crate::access::AccessLevel,
    /// A pending permission prompt from the agent.
    pub pending_permission: Option<crate::acp::PermissionRequest>,
    /// Token usage snapshot from the agent.
    pub usage: Option<crate::acp::UsageState>,
    /// Plan-first mode: research, roadmap and its steps. None until the mode is used.
    pub plan_mode: Option<PlanModeState>,
}

/// Reads in one turn: how many, which files, and how many re-read a file that had not changed.
#[derive(Default)]
pub(crate) struct ReadStats {
    /// Thread-wide tool call count when the turn started, so the turn log gets the turn's own count.
    tool_calls_at_start: usize,
    reads: usize,
    /// Tool call ids already counted: a read can be reported on both `tool_call` and `tool_call_update`.
    counted: HashSet<String>,
    /// Tool call ids whose files are already stamped; the paths may arrive only on the update.
    stamped: HashSet<String>,
    /// (normalized path, start line) -> content stamp of the last read; reading another range is not a re-read.
    ranges: HashMap<(String, u64), u64>,
    files: HashSet<String>,
    rereads: usize,
    read_bytes: u64,
    /// (tool call id, path) of edits already sent to the brain: a call's locations come on every update.
    fed_edits: HashSet<(String, String)>,
}

impl ReadStats {
    pub(crate) fn starting_at(tool_calls: usize) -> Self {
        Self { tool_calls_at_start: tool_calls, ..Self::default() }
    }

    /// One read tool call, counted once per id.
    pub(crate) fn count_call(&mut self, tool_call_id: &str) {
        if self.counted.insert(tool_call_id.to_string()) {
            self.reads += 1;
        }
    }

    /// True the first time a call's files are seen, so they are stamped once.
    pub(crate) fn first_files(&mut self, tool_call_id: &str) -> bool {
        self.stamped.insert(tool_call_id.to_string())
    }

    /// One file a read named; `stamp` is None when the file could not be read. True for an unchanged re-read.
    pub(crate) fn note_file(&mut self, path: String, line: u64, stamp: Option<(u64, u64)>) -> bool {
        self.files.insert(path.clone());
        let Some((stamp, bytes)) = stamp else { return false };
        self.read_bytes += bytes;
        let reread = self.ranges.insert((path, line), stamp) == Some(stamp);
        if reread {
            self.rereads += 1;
        }
        reread
    }

    /// True the first time a tool call names this path as an edit.
    pub(crate) fn first_edit(&mut self, tool_call_id: &str, path: &str) -> bool {
        self.fed_edits.insert((tool_call_id.to_string(), path.to_string()))
    }
}

/// A turn's read counts for the turn log.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ReadCounts {
    pub tool_calls: usize,
    pub reads: usize,
    pub unique_files: usize,
    pub rereads: usize,
    pub read_bytes: u64,
}

/// Content stamp and size of a file: FNV-1a of the bytes, or size and change time above 2 MB to stay cheap.
pub(crate) fn file_stamp(path: &std::path::Path) -> Option<(u64, u64)> {
    const HASH_LIMIT: u64 = 2 * 1024 * 1024;
    let metadata = std::fs::metadata(path).ok()?;
    let len = metadata.len();
    if len > HASH_LIMIT {
        let changed = metadata.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos() as u64;
        return Some((len.rotate_left(32) ^ changed, len));
    }
    let bytes = std::fs::read(path).ok()?;
    let hash = bytes.iter().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3));
    Some((hash ^ len, bytes.len() as u64))
}

impl Thread {
    pub fn new(agent_index: usize, cwd: String) -> Self {
        Self {
            turn_reads: ReadStats::default(),
            pr: None,
            review_notes: Vec::new(),
            id: new_thread_id(),
            title: "New thread".into(),
            agent_index,
            session_id: None,
            model: None,
            wanted_model: None,
            models: Vec::new(),
            model_notes: Vec::new(),
            model_config_id: None,
            efforts: Vec::new(),
            effort: None,
            wanted_effort: None,
            effort_config_id: None,
            session_opening: false,
            session_error: None,
            queued_prompt: None,
            follow_ups: Vec::new(),
            live_inbox: Vec::new(),
            steered: BTreeSet::new(),
            steering: false,
            sent_at: Default::default(),
            cwd,
            items: Vec::new(),
            state: ThreadState::Idle,
            turn_started: None,
            turn_started_at: None,
            turn_first_item: 0,
            last_turn: None,
            first_reply: None,
            tool_calls: 0,
            files_touched: BTreeSet::new(),
            turn_edited: Vec::new(),
            changes: Vec::new(),
            plan: Vec::new(),
            diffed_tool_calls: Default::default(),
            context: ContextUsage::default(),
            turns: 0,
            scroll_from_bottom: 0,
            archived: false,
            pinned: false,
            group_id: None,
            seen_turns: Some(0),
            owned_files: Vec::new(),
            checks: Vec::new(),
            checks_pending: false,
            last_activity: Instant::now(),
            last_active_at: std::time::SystemTime::now(),
            stall_warned: false,
            turn_generation: 0,
            review: Review::None,
            route_override: None,
            parent_thread_id: None,
            started_by_task: false,
            load_session_id: None,
            session_file: None,
            continue_from_file: None,
            agent_label: String::new(),
            commands: Vec::new(),
            modes: Vec::new(),
            current_mode: None,
            mode_config_id: None,
            access: Default::default(),
            pending_permission: None,
            usage: None,
            plan_mode: None,
        }
    }

    /// A thread you started yourself in the window: it asks you before tool calls and gets the admin tools.
    /// Workers (started by another thread or by `task_start`) never do.
    pub fn started_by_you(&self) -> bool {
        self.parent_thread_id.is_none() && !self.started_by_task
    }

    /// Read counts for the current or most recently finished turn.
    pub fn read_counts(&self) -> ReadCounts {
        let reads = &self.turn_reads;
        ReadCounts {
            tool_calls: self.tool_calls.saturating_sub(reads.tool_calls_at_start),
            reads: reads.reads,
            unique_files: reads.files.len(),
            rereads: reads.rereads,
            read_bytes: reads.read_bytes,
        }
    }
}

mod turn_updates;
mod turn_changes;
pub mod tool_details;
pub use tool_details::ToolDetails;
mod saved_context;
mod steered;
pub mod plan_mode;
pub use plan_mode::{PLAN_FIRST_MODE_ID, PlanModeState, PlanPhase, RoadmapStep, StepRunsIn, StepStatus};
mod text_paths;
use text_paths::*;
#[cfg(test)]
mod tests;
mod saved;
pub use saved::*;
