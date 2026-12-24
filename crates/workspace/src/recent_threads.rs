//! Ctrl+Tab while no file is shown: go back to the thread used before this one. Quick presses keep walking down the
//! list as it was at the first press, like Alt+Tab; after a pause the list starts again from the newest.

use std::time::{Duration, Instant};

use gpui_kit::*;

use crate::MiraiWindow;

/// Presses closer together than this walk further down the same list.
const KEEP_WALKING: Duration = Duration::from_millis(1200);

pub(crate) struct RecentCycle {
    list: Vec<String>,
    position: usize,
    moved_at: Instant,
}

/// Where the next press lands: one step past `position`, wrapping, skipping the thread that is open now.
pub(crate) fn next_position(list_len: usize, position: usize) -> usize {
    if list_len == 0 { 0 } else { (position + 1) % list_len }
}

impl MiraiWindow {
    pub(crate) fn open_recent_thread(&mut self, cx: &mut Context<Self>) {
        let fresh = self.recent_cycle.as_ref().is_none_or(|cycle| cycle.moved_at.elapsed() > KEEP_WALKING);
        if fresh {
            let open = self.selected_thread.clone();
            let mut list = self.hub.read().recent_threads();
            list.retain(|thread_id| self.hub.read().thread(thread_id).is_some_and(|thread| !thread.archived));
            if let Some(open) = &open {
                list.retain(|thread_id| thread_id != open);
                list.insert(0, open.clone());
            }
            self.recent_cycle = Some(RecentCycle { list, position: 0, moved_at: Instant::now() });
        }
        let Some(cycle) = self.recent_cycle.as_mut() else { return };
        if cycle.list.len() < 2 {
            return;
        }
        cycle.position = next_position(cycle.list.len(), cycle.position);
        cycle.moved_at = Instant::now();
        let thread_id = cycle.list[cycle.position].clone();
        self.open_thread(thread_id, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::next_position;

    #[::core::prelude::v1::test]
    fn presses_walk_down_and_wrap() {
        assert_eq!(next_position(3, 0), 1);
        assert_eq!(next_position(3, 2), 0);
        assert_eq!(next_position(0, 0), 0);
    }
}
