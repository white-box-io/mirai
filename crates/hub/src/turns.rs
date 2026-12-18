//! Threads, sessions, turns and models: everything that talks to the agents.

use agent::acp::{AgentEvent, SessionInfo, TurnInput};
use agent::pool::{AgentState, PoolEvent};
use agent::settings::Protocol;
use agent::thread::{ChatItem, Review, Thread, ThreadState};
use agent::{attachments, brain, orchestration, projects};

const MAX_EARLY_UPDATES_PER_SESSION: usize = 200;
const EARLY_UPDATES_KEPT_FOR: Duration = Duration::from_secs(300);
use crate::{delta_attach, repo_outline};
use std::sync::Arc;
use std::time::Duration;

/// How long a stopped turn may take to wind down before its agent is restarted.
const STOP_GRACE: Duration = Duration::from_secs(8);

/// Permission prompts go to you only for a thread you started yourself (no parent thread); child threads
/// auto-approve and their parent reviews the result.
fn asks_permissions(thread: &Thread) -> bool {
    thread.started_by_you()
}

/// Asks the agent to stop the turn; restarts the agent when it does not answer within `STOP_GRACE`.
async fn stop_prompt(
    pool: &Arc<agent::pool::Pool>,
    agent_index: usize,
    connection: &agent::acp::AcpConnection,
    session_id: &str,
    prompt: std::pin::Pin<&mut impl std::future::Future<Output = anyhow::Result<String>>>,
) -> anyhow::Result<String> {
    let _ = tokio::time::timeout(STOP_GRACE, connection.cancel(session_id)).await;
    match tokio::time::timeout(STOP_GRACE, prompt).await {
        Ok(_) => Ok("cancelled".to_string()),
        Err(_) => {
            pool.restart(agent_index).await;
            Ok("cancelled".to_string())
        }
    }
}

use crate::{Hub, HubMessage};

/// Turns that took this long get a desktop notification when they end.
const NOTIFY_AFTER: Duration = Duration::from_secs(20);
/// A running turn with no agent output this long is flagged as maybe stuck.
const STALL_AFTER: Duration = Duration::from_secs(3 * 60);
const LIMIT_PING_EVERY: Duration = Duration::from_secs(30 * 60);
const LIMIT_PING_AFTER_RESET_EVERY: Duration = Duration::from_secs(5 * 60);

mod thread_open;
mod account_choice;
mod session_open;
mod turn_run;
mod idle_watchdog;
mod turn_done;
mod model_settings;
mod turn_helpers;
pub(crate) use turn_helpers::today;
pub use turn_helpers::*;
#[cfg(test)]
mod tests;
