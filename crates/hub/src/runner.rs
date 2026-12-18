//! Runs the hub on a tokio task and hands out `HubHandle`s to talk to it.

use agent::pool::Pool;
use anyhow::{Context, Result};
use serde_json::Value;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tokio::sync::{mpsc, oneshot, watch};

use crate::{Hub, HubCall, HubMessage};

/// Ticks keep timers, RAM/CPU and limit pings fresh.
const TICK: Duration = Duration::from_millis(500);

const QUOTA_REFRESH: Duration = Duration::from_secs(15 * 60);

/// With nothing running, only every 4th tick (2 s) wakes the window, for RAM numbers and notices.
const IDLE_TICKS_PER_REDRAW: u64 = 4;

/// Cheap to clone. Read the hub with `read`, change it with `call` (waits for the answer) or `send`.
#[derive(Clone)]
pub struct HubHandle {
    hub: Arc<Mutex<Hub>>,
    messages: mpsc::UnboundedSender<HubMessage>,
    changes: watch::Receiver<u64>,
}

impl HubHandle {
    /// Short read access for drawing. Never hold it across an await.
    pub fn read(&self) -> MutexGuard<'_, Hub> {
        self.hub.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Run a call and wait for its JSON answer.
    pub async fn call(&self, call: HubCall) -> Result<Value> {
        let (reply_sender, reply) = oneshot::channel();
        self.messages.send(HubMessage::Call { call, reply: Some(reply_sender) }).ok().context("Mirai is closing")?;
        reply.await.context("Mirai did not answer")
    }

    /// Run a call without waiting for the answer.
    pub fn send(&self, call: HubCall) {
        let _ = self.messages.send(HubMessage::Call { call, reply: None });
    }

    /// The UI revision: moves only when something the window shows changed.
    pub fn revision(&self) -> u64 {
        self.read().revision()
    }

    /// Resolves after the hub changed (any event, call or tick).
    pub async fn changed(&mut self) -> bool {
        self.changes.changed().await.is_ok()
    }

    /// Waits for the write: used at shutdown, so nothing is lost.
    pub fn save(&self) {
        let writer = self.read().save_in_background();
        let _ = writer.join();
    }
}

/// Starts the agents and the hub loop. Must run inside a tokio runtime.
pub fn start(working_folder: String) -> HubHandle {
    let specs = agent::settings::load_agents().unwrap_or_default();
    let (pool_events, mut pool_event_stream) = mpsc::unbounded_channel();
    let pool = Pool::new(specs, pool_events);
    pool.run();
    let (messages, mut message_stream) = mpsc::unbounded_channel();
    let hub = Arc::new(Mutex::new(Hub::new(pool, messages.clone(), working_folder)));
    let (change_sender, changes) = watch::channel(0u64);
    let loop_hub = hub.clone();
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(TICK);
        let mut version = 0u64;
        let mut ticks = 0u64;
        loop {
            tokio::select! {
                Some(pool_event) = pool_event_stream.recv() => {
                    let mut hub = lock(&loop_hub);
                    hub.on_pool_event(pool_event);
                    hub.refresh_revision();
                }
                Some(message) = message_stream.recv() => {
                    let mut hub = lock(&loop_hub);
                    hub.on_message(message);
                    hub.refresh_revision();
                }
                _ = ticker.tick() => {
                    ticks += 1;
                    let mut hub = lock(&loop_hub);
                    let had_notice = hub.notice.is_some();
                    hub.on_tick();
                    let quiet = !hub.has_live_work() && had_notice == hub.notice.is_some();
                    if quiet && ticks % IDLE_TICKS_PER_REDRAW != 0 {
                        continue;
                    }
                }
            }
            version += 1;
            let _ = change_sender.send(version);
        }
    });
    refresh_quotas_every_while_running(messages.clone());
    HubHandle { hub, messages, changes }
}

/// Quota is read when a process starts; this keeps it fresh. Same call as the "Refresh quotas" button.
fn refresh_quotas_every_while_running(messages: mpsc::UnboundedSender<HubMessage>) {
    tokio::spawn(async move {
        let first_refresh = tokio::time::Instant::now() + QUOTA_REFRESH;
        let mut ticker = tokio::time::interval_at(first_refresh, QUOTA_REFRESH);
        loop {
            ticker.tick().await;
            if messages.send(HubMessage::Call { call: HubCall::RefreshQuotas, reply: None }).is_err() {
                return;
            }
        }
    });
}

fn lock(hub: &Arc<Mutex<Hub>>) -> MutexGuard<'_, Hub> {
    hub.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}
