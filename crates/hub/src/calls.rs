//! Every action on Mirai, from the window, the Claude panel or mirai-mcp. Each answers with JSON.

use agent::changes::DiffLineKind;
use agent::orchestration;
use agent::projects;
use agent::thread::{ChatItem, Review, Thread, ThreadState};
use serde_json::{Value, json};

use crate::{Hub, HubMessage, owns_guard, output_trim};

pub enum HubCall {
    ListAgents,
    RunProjectChecks { project: String },
    ProjectProblems { project: String },
    ListThreads,
    /// `agent_id` may also be "auto" or a provider name (codex, kiro, …): the best free account is picked.
    /// `parent_thread_id`: the thread that started it through MCP, which reviews it. None = you started it.
    StartTask { agent_id: String, prompt: String, cwd: Option<String>, model: Option<String>, owns: Vec<String>, template: Option<String>, parent_thread_id: Option<String> },
    /// Empty thread, ready for a first message. `agent_id` None = the default agent.
    NewThread { agent_id: Option<String>, cwd: Option<String> },
    /// New thread whose first message tells the agent to read `file_path`. `agent_index` None = the default agent.
    ThreadFromFile { project_folder: String, agent_index: Option<usize>, title: String, file_path: String },
    /// Sessions an agent stored for a folder (Claude Code's own history). Answered asynchronously.
    StoredSessions { agent_id: String, cwd: String },
    /// One plain-text question through a throwaway session on this account (prompt improver without an API key). Answered asynchronously.
    OneShot { agent_id: String, cwd: String, prompt: String },
    /// Start an added MCP server if needed and save its tool list (Settings → MCP servers).
    ListMcpTools { server: String },
    /// A thread that reopens one of those stored sessions.
    OpenStoredSession { agent_id: String, cwd: String, session_id: String, title: String },
    PickAgent { provider: Option<String> },
    ThreadDiff { thread_id: String },
    ReviewNoteAdd { thread_id: String, note: agent::review_notes::ReviewNote },
    ReviewNoteRemove { thread_id: String, note_id: String },
    ReviewNotesClear { thread_id: String },
    ThreadSendReview { thread_id: String },
    ThreadSendPrFixes { thread_id: String, include_checks: bool, include_comments: bool },
    ThreadSetPr { thread_id: String, pr: agent::thread::PrLink },
    SetPrWatchActive { active: bool },
    ReviewWithWorker { thread_id: String, agent_id: Option<String> },
    ThreadArchive { thread_id: String, archived: bool },
    ThreadPin { thread_id: String, pinned: bool },
    GroupCreate { project: String, name: String, color: crate::thread_groups::GroupColor },
    GroupRename { group_id: String, name: String },
    GroupSetColor { group_id: String, color: crate::thread_groups::GroupColor },
    GroupDelete { group_id: String },
    ThreadSetGroup { thread_id: String, group_id: Option<String> },
    ListGroups { project: Option<String> },
    RecentThreads,
    /// You have the thread open: its finished turns are read.
    ThreadSeen { thread_id: String },
    /// Points an idle thread at another folder (a worktree thread goes back to the main project). The chat carries over.
    ThreadSetCwd { thread_id: String, cwd: String },
    ThreadExport { thread_id: String, folder: Option<String> },
    ThreadRename { thread_id: String, title: String },
    /// New thread in the same folder holding the chat up to and including item `upto_item`.
    ThreadBranch { thread_id: String, upto_item: usize },
    ThreadDelete { thread_id: String },
    /// Deletes several threads and saves once.
    ThreadDeleteMany { thread_ids: Vec<String> },
    /// Move a thread to another account or provider; the chat carries over.
    ThreadMove { thread_id: String, agent_id: String },
    ThreadSetModel { thread_id: String, model: String },
    ThreadSetEffort { thread_id: String, effort: String },
    /// Smart routing for one thread, whatever the Settings switch says.
    ThreadSetRouting { thread_id: String, on: bool },
    /// Opens the thread's session now (models and modes load), without sending anything.
    ThreadWarm { thread_id: String },
    Usage,
    TemplatesList,
    SendMessage { thread_id: String, prompt: String },
    /// A new thread in the same project that starts by reading this thread's session summary file.
    ThreadContinueFromFile { thread_id: String },
    /// Shrinks a long thread with the agent's own /compact command (agents that have one).
    CompactThread { thread_id: String },
    /// Sends a cached answer's question to the agent again.
    RunAgain { thread_id: String },
    /// Removes one queued follow-up and returns its text (to edit it, or drop it).
    FollowUpTake { thread_id: String, index: usize },
    /// Sends one queued message now: into the running turn when the agent takes it, else after a soft stop.
    /// None stops the turn and sends all of them.
    FollowUpSendNow { thread_id: String, index: Option<usize> },
    /// A message that waits for the end of the running turn (`SendMessage` reaches it while it works).
    QueueMessage { thread_id: String, prompt: String },
    /// An agent's tool step: the messages that arrived while it worked, as one block (empty when none).
    TakeInbox { thread_id: String },
    ReadThread { thread_id: String },
    StopThread { thread_id: String },
    Project(ProjectCall),
    /// The OpenCode config changed (kaggle switch): restart all OpenCode agents.
    RestartOpencode,
    RestartAgent { agent_id: String },
    SetDefaultAgent { agent_id: String },
    /// "Keep agents ready" switch: a spare session on the default account.
    SetKeepReady { enabled: bool },
    SetKeepWarm { agent_id: String, on: bool },
    /// Hide an account (it stops and takes no work) or show it again. Saved in agents.json.
    SetAgentHidden { agent_id: String, hidden: bool },
    /// Mirai agent on or off for one API-key provider (base id). Saved in agents.json under `miraiAgent`.
    SetMiraiAgent { provider: String, enabled: bool, model: Option<String> },
    /// Remove an account from agents.json (leaves its local data folder intact on disk).
    RemoveAgent { agent_id: String },
    SetTheme { dark: bool },
    KaggleRefresh,
    /// Ask every Codex account for its quota (other providers have no quota API).
    RefreshQuotas,
    SetNotifications { on: bool },
    SetSpeakResults { on: bool },
    /// `reader_thread` read this thread's result or diff: the review is done when the reader started the thread.
    ReviewSeen { thread_id: String, reader_thread: Option<String> },
    /// Threads whose finished work waits for review: those `caller_thread` started, or all when you ask (None).
    ListReviews { caller_thread: Option<String> },
    /// Send a fix note back to the worker (marks the review "fix sent"). A thread may fix only its own workers.
    ReviewFix { thread_id: String, note: String, caller_thread: Option<String> },
    /// Answer a pending permission prompt on a thread. `option_id` None = cancel.
    PermissionAnswer { thread_id: String, request_id: u64, option_id: Option<String> },
    /// What the thread's agent may do without asking. Also the level new threads start on.
    ThreadSetAccess { thread_id: String, level: agent::access::AccessLevel },
    /// Adds a command rule ("cargo check") to the thread's project; a waiting prompt it covers is allowed.
    AllowCommand { thread_id: String, command: String },
    /// Removes a command rule from the thread's project.
    ForgetCommand { thread_id: String, command: String },
    /// Change the session mode on a thread.
    ThreadSetMode { thread_id: String, mode_id: String },
    /// Plan first: the agent's roadmap (from the roadmap_propose tool). Moves the thread from researching to proposed.
    RoadmapPropose { thread_id: String, steps: Vec<agent::thread::RoadmapStep> },
    /// Plan first: approve the proposed roadmap. Starts the sub-thread steps and tells the thread to run the rest.
    RoadmapApprove { thread_id: String },
    /// Plan first: the roadmap as text for the composer (`text`), to edit and send back.
    RoadmapEdit { thread_id: String },
    /// Success rate, time and fix rounds per provider and account, over the last `days`.
    Scorecard { days: u32 },
    /// Steps run one after another in `cwd`; each gets the previous step's last reply.
    StartChain { cwd: Option<String>, steps: Vec<crate::ChainStep>, parent_thread_id: Option<String> },
    ListChains,
    CancelChain { chain_id: String },
    ResumeChain { chain_id: String },
    DropChain { chain_id: String },
    ClearNotice,
    /// A new agent team: a leader thread on `leader_agent` (None = default) with the first members as its workers.
    TeamStart { task: String, cwd: Option<String>, leader_agent: Option<String>, leader_model: Option<String>, leader_effort: Option<String>, members: Vec<team::MemberSpec>, growth: team::Growth, max_size: usize },
    /// A post in the team room. `caller_thread` None = you, then `team_id` (or the leader thread id) names the team.
    /// `reply_to` hangs it under that post's thread.
    TeamPost { team_id: Option<String>, caller_thread: Option<String>, text: String, reply_to: Option<u64> },
    TeamRead { team_id: Option<String>, caller_thread: Option<String>, since: u64 },
    /// From the leader: waits for your approval with "Ask me first". From you: starts at once.
    TeamAddMember { team_id: Option<String>, caller_thread: Option<String>, spec: team::MemberSpec },
    /// Your Approve or Decline on a request card in the room.
    TeamAnswer { team_id: String, post_id: u64, approve: bool },
    TeamRemoveMember { team_id: Option<String>, caller_thread: Option<String>, name: String },
    /// You opened the room: its posts count as seen.
    TeamSeen { team_id: String },
    /// A shared note from a member (MCP) or you (`caller_thread` None). `owner` = a to-do for one member.
    TeamNoteAdd { team_id: Option<String>, caller_thread: Option<String>, kind: team::NoteKind, text: String, owner: Option<String> },
    TeamNoteDone { team_id: Option<String>, caller_thread: Option<String>, note_id: u64, done: bool },
    TeamNoteRemove { team_id: Option<String>, caller_thread: Option<String>, note_id: u64 },
    /// Leader only: move a task from one member to another; the new owner gets the history and the files.
    TeamHandoff { caller_thread: String, task: String, from: String, to: String, reason: String },
    /// A reviewer's findings on a file, or its approval when nothing must or should be fixed.
    TeamReview { caller_thread: String, file: String, text: String, findings: Vec<team::Finding> },
}

pub enum ProjectCall {
    List,
    /// Makes the folder if missing (its parent must exist), then adds it.
    Create { folder: String },
    Select { folder: String },
    Rename { folder: String, name: String },
    Archive { folder: String, archived: bool },
    /// Takes it off the list. Never deletes anything on disk.
    Remove { folder: String },
    ToggleFolded { folder: String },
    SetRules { folder: String, rules: String },
    /// Paths relative to the project folder.
    SetPinned { folder: String, files: Vec<String> },
    /// Shell command run after a worker turn ends with file changes. Empty string clears it.
    SetCheckCommand { folder: String, command: String },
    /// action: create | rename | remove | show | assign (folder into `name`; empty name = none).
    Workspace { action: String, name: String, new_name: String, folder: String },
}

/// "F:/a/b/" -> "F:\a\b", so folders from MCP match ones picked in the window.
pub fn windows_folder(folder: &str) -> String {
    let folder = folder.trim().replace('/', "\\");
    let trimmed = folder.trim_end_matches('\\');
    if trimmed.ends_with(':') { format!("{trimmed}\\") } else { trimmed.to_string() }
}

pub(crate) fn error(message: impl Into<String>) -> Value {
    json!({ "error": message.into() })
}

mod call_dispatch;
mod agent_calls;
mod mirai_agent_calls;
mod project_calls;
mod scorecard_diff;
pub use scorecard_diff::*;
