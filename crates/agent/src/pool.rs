//! The agent pool. Agents start only when work needs them (a session, a turn, or `activate`),
//! never all at launch. Starts are gated so a burst does not spike RAM and CPU.
//! Idle agents are trimmed (RAM), then frozen (CPU), then stopped; a task starts or thaws them again.

use anyhow::{Context, Result};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, RwLock as StdRwLock};
use std::time::{Duration, Instant};
use tokio::sync::{mpsc, RwLock, Semaphore};

use crate::acp::{AcpConnection, AgentEvent, SessionInfo};
use crate::shared_opencode;
use crate::settings::{AccountLimit, AgentSpec};
use crate::spares::{SpareSession, SpareStore, MAX_WARM_AGENTS};
use crate::winproc::{self, AgentJob, Usage};

type BoxedTask = std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>>;

const TRIM_AFTER: Duration = Duration::from_secs(30);
/// A freshly started agent nobody used yet is trimmed this soon, so launch never piles up RAM.
const TRIM_FRESH_AFTER: Duration = Duration::from_secs(3);
const FREEZE_AFTER: Duration = Duration::from_secs(120);
/// Idle agents that keep burning CPU (Qoder polls) are frozen this early instead.
const FREEZE_BUSY_IDLE_AFTER: Duration = Duration::from_secs(30);
const IDLE_CPU_LIMIT_PERCENT: f32 = 0.5;
/// An agent nobody used for this long is stopped; the next task starts it again.
const IDLE_STOP_AFTER: Duration = Duration::from_secs(20 * 60);
/// Longest wait for an agent that is still starting.
const START_WAIT: Duration = Duration::from_secs(90);
const RESTART_DELAY: Duration = Duration::from_secs(5);
/// An exit within this time of being ready counts as a quick exit (signed out, broken install).
const STABLE_AFTER: Duration = Duration::from_secs(60);
/// After this many quick exits in a row the agent is not restarted until you log in or restart it.
pub const MAX_QUICK_EXITS: u32 = 3;

/// Counts the exit and says whether the agent should be started again.
fn note_exit(status: &mut AgentStatus) -> bool {
    let lived_long = status.ready_since.is_some_and(|ready| ready.elapsed() >= STABLE_AFTER);
    status.quick_exits = if lived_long { 0 } else { status.quick_exits + 1 };
    status.quick_exits < MAX_QUICK_EXITS
}

fn is_stable(status: &AgentStatus) -> bool {
    status.ready_since.is_some_and(|ready| ready.elapsed() >= STABLE_AFTER)
}
/// How many agents may be starting at the same moment.
const PARALLEL_STARTS: usize = 6;
const KEPT_LOG_LINES: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentState {
    /// Not running; starts when work needs it.
    Stopped,
    Starting,
    Ready,
    Busy,
    Frozen,
    Down,
}

#[derive(Debug, Clone)]
pub struct AgentStatus {
    pub state: AgentState,
    pub pid: Option<u32>,
    pub last_active: Instant,
    pub trimmed: bool,
    pub usage: Usage,
    pub peak_ram_bytes: u64,
    pub cpu_percent: f32,
    pub start_time_ms: Option<u128>,
    pub ready_since: Option<Instant>,
    pub restarts: u32,
    /// Exits in a row that came soon after the start; at [`MAX_QUICK_EXITS`] the agent stays down.
    pub quick_exits: u32,
    /// Sessions being opened or loaded right now. The process counts as busy meanwhile, so it is never
    /// frozen halfway through a `session/new` (a frozen process never answers: the thread hangs on Loading).
    pub opening_sessions: u32,
    pub busy_turns: u32,
    pub recent_logs: VecDeque<String>,
    /// Out of quota: from T3's records, or a turn failed with a limit message. Cleared by a good ping.
    pub limit: Option<AccountLimit>,
    pub last_limit_ping: Option<Instant>,
    /// Has had a session or a turn since it started.
    pub used: bool,
    /// Provider-reported quota (Codex), with when it was read.
    pub quota: Option<crate::quota::Quota>,
}

impl AgentStatus {
    fn new(limit: Option<AccountLimit>) -> Self {
        Self {
            state: AgentState::Stopped,
            pid: None,
            last_active: Instant::now(),
            trimmed: false,
            usage: Usage::default(),
            peak_ram_bytes: 0,
            cpu_percent: 0.0,
            start_time_ms: None,
            ready_since: None,
            restarts: 0,
            quick_exits: 0,
            opening_sessions: 0,
            busy_turns: 0,
            recent_logs: VecDeque::new(),
            limit,
            last_limit_ping: None,
            used: false,
            quota: None,
        }
    }
}

pub struct AgentSlot {
    pub spec: AgentSpec,
    pub status: Mutex<AgentStatus>,
    /// Hidden in Settings → Accounts (`enabled: false` in agents.json): it takes no work until shown again.
    pub hidden: std::sync::atomic::AtomicBool,
    connection: RwLock<Option<Arc<AcpConnection>>>,
    /// Wakes callers waiting for a `Starting` agent when it becomes ready, down or stopped.
    state_changed: tokio::sync::Notify,
}

/// An agent event tagged with which agent sent it.
#[derive(Debug, Clone)]
pub struct PoolEvent {
    pub agent_index: usize,
    pub event: AgentEvent,
}

/// OpenCode accounts that share one process (see `shared_opencode.rs`).
struct SharedGroup {
    members: Vec<usize>,
    spec: AgentSpec,
    connection: tokio::sync::Mutex<Option<Arc<AcpConnection>>>,
}

pub struct Pool {
    /// Only ever appended to, so an index stays valid for the whole run.
    agents: StdRwLock<Vec<Arc<AgentSlot>>>,
    job: Option<Arc<AgentJob>>,
    events: mpsc::UnboundedSender<PoolEvent>,
    start_gate: Arc<Semaphore>,
    shared: Option<Arc<SharedGroup>>,
    /// Session id -> agent, so events of the shared process reach the right account.
    routes: Mutex<HashMap<String, usize>>,
    spares: Mutex<SpareStore>,
    warm: Mutex<WarmConfig>,
    /// Accounts with "Keep warm": never frozen or idle-stopped, restarted when they exit, always with a spare.
    kept_warm: Mutex<std::collections::HashSet<usize>>,
    restarts: Mutex<crate::spares::RestartTracker>,
}

/// Which agents keep a spare session ready, and for which folder.
#[derive(Default, Clone, PartialEq, Debug)]
struct WarmConfig {
    agents: Vec<usize>,
    cwd: String,
}

impl Pool {
    pub fn new(mut specs: Vec<AgentSpec>, events: mpsc::UnboundedSender<PoolEvent>) -> Arc<Self> {
        let members: Vec<usize> = (0..specs.len()).filter(|&index| shared_opencode::can_share(&specs[index])).collect();
        let shared = (members.len() >= 2).then(|| {
            for &index in &members {
                specs[index].default_model = Some(shared_opencode::default_model(&specs[index]));
            }
            let member_specs: Vec<AgentSpec> = members.iter().map(|&index| specs[index].clone()).collect();
            Arc::new(SharedGroup { spec: shared_opencode::process_spec(&member_specs), members, connection: Default::default() })
        });
        let agents = specs.into_iter().map(new_slot).collect();
        Arc::new(Self {
            agents: StdRwLock::new(agents),
            job: AgentJob::new().map(Arc::new),
            events,
            start_gate: Arc::new(Semaphore::new(PARALLEL_STARTS)),
            shared,
            routes: Mutex::new(HashMap::new()),
            spares: Mutex::new(SpareStore::default()),
            warm: Mutex::new(WarmConfig::default()),
            kept_warm: Mutex::new(Default::default()),
            restarts: Mutex::new(Default::default()),
        })
    }

    /// Drops the route of a deleted thread's session and its connection state.
    pub fn forget_session(self: &Arc<Self>, session_id: &str) {
        let Some(agent_index) = self.routes.lock_recovering().remove(session_id) else { return };
        let Ok(handle) = tokio::runtime::Handle::try_current() else { return };
        let pool = self.clone();
        let session_id = session_id.to_string();
        handle.spawn(async move {
            if let Some(connection) = pool.connection(agent_index).await {
                connection.forget_session(&session_id).await;
            }
        });
    }

    fn shared_group_of(&self, agent_index: usize) -> Option<Arc<SharedGroup>> {
        self.shared.clone().filter(|group| group.members.contains(&agent_index))
    }

}

mod sessions;
mod warm;
mod slots;
mod lifecycle;
mod connections;
mod idle;
mod slot_helpers;
pub use slot_helpers::*;
#[cfg(test)]
mod tests;
