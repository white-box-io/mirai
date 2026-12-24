//! One slow clock moves every working mark (rings, the 3 × 3 grid, the turn's seconds). It runs only while an
//! agent works and the window is in front, and draws only the sidebar and the frame, never the chat.

use std::time::Duration;

use gpui_kit::*;

use super::MmwmWindow;
use super::regions::Region;
use crate::data::thread_status::RowPhase;

const PULSE: Duration = Duration::from_millis(110);
/// How often to look whether something works again.
const REST: Duration = Duration::from_millis(500);

pub(super) fn run_pulse(cx: &mut Context<MmwmWindow>) -> Task<()> {
    cx.spawn(async move |this, cx| {
        loop {
            let Ok(moving) = this.update(cx, |this, cx| this.pulse_once(cx)) else { break };
            cx.background_executor().timer(if moving { PULSE } else { REST }).await;
        }
    })
}

impl MmwmWindow {
    /// Moves the marks one frame when something shown works; false when all is still.
    fn pulse_once(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.window_active {
            return false;
        }
        let in_sidebar = self.show_sidebar && self.snapshot.running_agents > 0;
        let in_frame = self.shown.composer.running || self.snapshot.tabs.iter().any(|tab| tab.phase == RowPhase::Working);
        if !in_sidebar && !in_frame {
            return false;
        }
        self.frame = self.frame.wrapping_add(1);
        if in_sidebar {
            self.redraw(Region::Sidebar, cx);
        }
        if in_frame {
            self.redraw(Region::Frame, cx);
        }
        true
    }
}
