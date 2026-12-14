//! Whether an agent drove the window recently, and what it aimed at, so the window can draw its cursor.

use std::sync::Mutex;
use std::time::{Duration, Instant};

/// How long the "agent is using the screen" mark stays after the last agent action.
pub const BUSY_FOR: Duration = Duration::from_secs(2);

/// The window rectangle the agent aimed at. Width and height are 0 for a plain point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AgentAim {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

static LAST_ACTION: Mutex<Option<Instant>> = Mutex::new(None);
static LAST_AIM: Mutex<Option<AgentAim>> = Mutex::new(None);

/// Called by the UI driver for every action an agent takes.
pub fn note_agent_action() {
    if let Ok(mut last) = LAST_ACTION.lock() {
        *last = Some(Instant::now());
    }
}

/// Called by the UI driver with the rectangle an agent aims at (a point when width and height are 0).
pub fn note_agent_aim(x: f32, y: f32, width: f32, height: f32) {
    if let Ok(mut aim) = LAST_AIM.lock() {
        *aim = Some(AgentAim { x, y, width, height });
    }
}

pub fn agent_busy() -> bool {
    LAST_ACTION.lock().ok().and_then(|last| *last).is_some_and(|at| at.elapsed() < BUSY_FOR)
}

/// Where the agent's cursor should be drawn: only while it is busy.
pub fn agent_aim() -> Option<AgentAim> {
    if agent_busy() { LAST_AIM.lock().ok().and_then(|aim| *aim) } else { None }
}
