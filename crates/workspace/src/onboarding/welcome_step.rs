//! Step 1: the headline, one line about the agents, "Get started" and the provider ring.

use gpui_kit::*;

use super::detect::{FAMILIES, is_live};
use super::logic::agent_list;
use super::provider_ring::{Ring, render_ring};
use super::screen::{ButtonSpec, Screen, stage_size};
use super::Action;
use crate::MiraiWindow;

impl MiraiWindow {
    pub(super) fn welcome_screen(&self, window: &Window, cx: &App) -> Screen {
        let names: Vec<&str> = FAMILIES.iter().map(|family| family.name).collect();
        let mut screen = Screen::new("Meet Mirai,", "every agent in one workspace", format!("{}, side by side on your computer.", agent_list(&names)));
        screen.inline_actions = true;
        screen.primary = Some(ButtonSpec::primary("Get started", Action::Next));
        screen.stage_clips = true;
        screen.stage = Some(self.ring_stage(window, cx, false));
        screen
    }

    /// The ring centred in the stage; shared with the last step.
    pub(super) fn ring_stage(&self, window: &Window, cx: &App, numbered: bool) -> AnyElement {
        let rows = self.onboarding.agents.as_deref().unwrap_or(&[]);
        let ring = Ring { artwork: &self.onboarding.artwork, dark: theme::is_dark(cx), started: self.onboarding.ring_started, stage: stage_size(window, numbered) };
        div().size_full().relative().child(render_ring(ring, &|key| is_live(rows, key), window, cx)).into_any_element()
    }
}
