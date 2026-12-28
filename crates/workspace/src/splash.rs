//! The start screen: Mirai's logo, version and what is loading, over the window for its first moment.
//! It goes once the agents list is read and a short minimum time has passed, so it never just flashes.

use gpui_kit::component::v_flex;
use gpui_kit::*;
use std::time::{Duration, Instant};

use crate::MiraiWindow;

const SHOWN_AT_LEAST: Duration = Duration::from_millis(900);
const SHOWN_AT_MOST: Duration = Duration::from_secs(4);

pub(crate) struct Splash {
    started: Instant,
    done: bool,
}

impl Splash {
    pub(crate) fn new() -> Self {
        Self {
            started: Instant::now(),
            done: false,
        }
    }

    pub(crate) fn is_done(&self) -> bool {
        self.done
    }
}

impl MiraiWindow {
    /// What Mirai is doing now, for the status line; None once it is ready.
    fn splash_status(&self) -> Option<String> {
        let hub = self.hub.read();
        let agents = hub.pool.all_agents();
        if agents.is_empty() {
            return Some("Reading accounts…".into());
        }
        if hub.threads.is_empty() && hub.projects.is_empty() {
            return Some("Loading projects…".into());
        }
        None
    }

    /// The start screen over the whole window, or None once it has gone.
    pub(crate) fn render_splash(&mut self, cx: &App) -> Option<AnyElement> {
        if self.splash.done {
            return None;
        }
        let elapsed = self.splash.started.elapsed();
        let status = self.splash_status();
        if elapsed >= SHOWN_AT_MOST || (elapsed >= SHOWN_AT_LEAST && status.is_none()) {
            self.splash.done = true;
            return None;
        }
        let palette = ::theme::palette(cx);
        Some(
            v_flex()
                .id("splash")
                .absolute()
                .inset_0()
                .items_center()
                .justify_center()
                .gap_3()
                .bg(palette.panel)
                .occlude()
                .child(crate::mirai_mark::mirai_mark(px(72.), cx))
                .children(crate::status_bar::app_version().map(|version| div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text_muted).child(format!("v{version}"))))
                .child(div().mt_4().text_size(ui::kit::tokens::text_ui(cx)).text_color(palette.text_muted).child(status.unwrap_or_else(|| "Starting…".into())))
                .into_any_element(),
        )
    }
}
