//! Agents waking each other can go round forever. After this many agent-to-agent wakes without a post from you,
//! the team pauses until you write in the room.

use crate::Team;

pub const AGENT_WAKES_BEFORE_PAUSE: u32 = 30;

impl Team {
    /// Counts one agent waking another. False when the team is (now) paused and the wake must not happen.
    pub fn allow_agent_wake(&mut self) -> bool {
        if self.paused {
            return false;
        }
        self.agent_wakes_since_you += 1;
        if self.agent_wakes_since_you > AGENT_WAKES_BEFORE_PAUSE {
            self.paused = true;
            return false;
        }
        true
    }

    /// You wrote in the room: the count starts over and a pause ends.
    pub fn you_posted(&mut self) {
        self.agent_wakes_since_you = 0;
        self.paused = false;
    }
}
