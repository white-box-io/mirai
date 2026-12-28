//! The first-launch welcome tour, ported from Synara's onboarding: a full-window overlay over the app
//! with a top bar, the ASCII landscape and five steps (welcome, agents, import, appearance, ready).
//! Enter goes on, Esc skips. Finishing or skipping saves `onboarding_done` so it shows once;
//! `MiraiWindow::open_onboarding` plays it again.

mod agents_step;
mod appearance_step;
mod artwork;
mod backdrop;
mod detect;
mod header;
mod import_step;
mod logic;
mod provider_ring;
mod ready_step;
mod screen;
mod tokens;
mod welcome_step;

use gpui_kit::*;
use std::time::Instant;

use crate::{MiraiWindow, SettingsTab};
use appearance_step::Appearance;
use artwork::Artwork;
use detect::{AgentRow, AgentState, detect};
use import_step::ImportProgress;
use logic::{Step, next_step, previous_step, step_number, step_total, visible_steps};
use screen::render_screen;

/// What a tour button or key does.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Action {
    Next,
    Back,
    Skip,
    Redetect,
    ImportSetup,
    OpenProject,
    OpenAccounts,
    OpenUrl(&'static str),
    ToggleAgent(usize),
    ChooseAppearance(Appearance),
}

pub(crate) struct Onboarding {
    open: bool,
    step: Step,
    focus: FocusHandle,
    focus_pending: bool,
    artwork: Artwork,
    /// Read when the tour first draws, and again on Re-detect.
    agents: Option<Vec<AgentRow>>,
    /// When the ring last appeared; its entrance and loops count from here.
    ring_started: Instant,
    import: ImportProgress,
    /// An earlier setup (T3, PointX4) that can still be copied in.
    import_available: bool,
    /// Once the import step has been shown it stays in the tour, even after importing.
    import_latched: bool,
    appearance: Appearance,
}

impl Onboarding {
    pub(crate) fn new(cx: &mut Context<MiraiWindow>) -> Self {
        let open = !agent::store::load_preferences().onboarding_done;
        Self {
            open,
            step: Step::Welcome,
            focus: cx.focus_handle(),
            focus_pending: open,
            artwork: Artwork::default(),
            agents: None,
            ring_started: Instant::now(),
            import: ImportProgress::Idle,
            import_available: open && agent::import::is_needed(),
            import_latched: false,
            appearance: Appearance::Light,
        }
    }
}

/// Enter with no modifier.
fn is_plain_key(event: &KeyDownEvent, key: &str) -> bool {
    let modifiers = event.keystroke.modifiers;
    event.keystroke.key == key && !modifiers.control && !modifiers.alt && !modifiers.shift && !modifiers.platform
}

impl MiraiWindow {
    /// Plays the tour again from the first step.
    pub fn open_onboarding(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let focus = self.onboarding.focus.clone();
        self.onboarding = Onboarding {
            open: true,
            focus,
            focus_pending: true,
            import_available: agent::import::is_needed(),
            appearance: if theme::is_dark(cx) { Appearance::Dark } else { Appearance::Light },
            ..Onboarding::new(cx)
        };
        window.refresh();
        cx.notify();
    }

    fn steps(&self) -> Vec<Step> {
        visible_steps(self.onboarding.import_latched || self.import_offered())
    }

    fn primary_action(&self) -> Action {
        match self.onboarding.step {
            Step::Import if self.onboarding.import_available => Action::ImportSetup,
            Step::Ready => Action::OpenProject,
            _ => Action::Next,
        }
    }

    fn onboarding_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.onboarding.import, ImportProgress::Running) {
            return;
        }
        if is_plain_key(event, "enter") {
            self.onboarding_do(self.primary_action(), window, cx);
            cx.stop_propagation();
        } else if is_plain_key(event, "escape") {
            self.onboarding_do(Action::Skip, window, cx);
            cx.stop_propagation();
        }
    }

    pub(crate) fn onboarding_do(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.onboarding.import, ImportProgress::Running) && action != Action::Redetect {
            return;
        }
        match action {
            Action::Next => self.go_to(next_step(&self.steps(), self.onboarding.step)),
            Action::Back => self.go_to(previous_step(&self.steps(), self.onboarding.step)),
            Action::Skip => self.finish_onboarding(window, cx),
            Action::Redetect => self.onboarding.agents = Some(detect(&self.hub)),
            Action::ImportSetup => self.start_import(cx),
            Action::OpenProject => {
                self.finish_onboarding(window, cx);
                self.pick_project_folder(cx);
            }
            Action::OpenAccounts => {
                self.finish_onboarding(window, cx);
                self.open_settings(SettingsTab::Accounts, cx);
            }
            Action::OpenUrl(url) => cx.open_url(url),
            Action::ToggleAgent(index) => self.toggle_agent(index),
            Action::ChooseAppearance(appearance) => self.choose_appearance(appearance, window, cx),
        }
        cx.notify();
    }

    fn go_to(&mut self, step: Step) {
        self.onboarding.step = step;
        match step {
            Step::Agents => self.onboarding.agents = Some(detect(&self.hub)),
            Step::Welcome | Step::Ready => self.onboarding.ring_started = Instant::now(),
            Step::Import => self.onboarding.import_latched = true,
            Step::Appearance => {}
        }
    }

    fn toggle_agent(&mut self, index: usize) {
        let Some(row) = self.onboarding.agents.as_mut().and_then(|rows| rows.get_mut(index)) else { return };
        let hidden = row.state == AgentState::Connected;
        for agent_id in &row.agent_ids {
            self.hub.send(hub::HubCall::SetAgentHidden { agent_id: agent_id.clone(), hidden });
        }
        row.state = if hidden { AgentState::Disabled } else { AgentState::Connected };
    }

    fn finish_onboarding(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut preferences = agent::store::load_preferences();
        preferences.onboarding_done = true;
        agent::store::save_preferences(&preferences);
        self.onboarding = Onboarding { open: false, focus_pending: false, agents: None, import_latched: false, ..Onboarding::new(cx) };
        window.focus(&self.focus_handle, cx);
    }

    /// The tour over the whole window below the title bar, or None when it is not showing.
    pub(crate) fn render_onboarding(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.onboarding.open || !self.splash.is_done() {
            return None;
        }
        if self.onboarding.agents.is_none() {
            self.onboarding.agents = Some(detect(&self.hub));
            self.onboarding.ring_started = Instant::now();
        }
        if self.onboarding.focus_pending {
            self.onboarding.focus_pending = false;
            let focus = self.onboarding.focus.clone();
            window.defer(cx, move |window, cx| window.focus(&focus, cx));
        }
        if self.onboarding.step == Step::Import {
            self.onboarding.import_latched = true;
        }
        let steps = self.steps();
        let step = self.onboarding.step;
        let number = step_number(&steps, step);
        let screen = match step {
            Step::Welcome => self.welcome_screen(window, cx),
            Step::Agents => self.agents_screen(number.clone(), window, cx),
            Step::Import => self.import_screen(number.clone(), cx),
            Step::Appearance => self.appearance_screen(number.clone(), cx),
            Step::Ready => self.ready_screen(window, cx),
        };

        let dark = theme::is_dark(cx);
        let background = ::theme::palette(cx).panel;
        let header = header::render_header(&number, &step_total(&steps), cx);
        let landscape = backdrop::landscape(self.onboarding.artwork.backdrop(dark), dark, window);
        // Each step settles in with a short fade and rise as you move through the tour.
        let step_key = match step {
            Step::Welcome => "onboarding-step-welcome",
            Step::Agents => "onboarding-step-agents",
            Step::Import => "onboarding-step-import",
            Step::Appearance => "onboarding-step-appearance",
            Step::Ready => "onboarding-step-ready",
        };
        let body = ui::motion::page_enter(div().relative().flex().flex_col().flex_1().min_h_0().child(render_screen(screen, window, cx)), step_key);
        Some(
            div()
                .id("onboarding")
                .absolute()
                .top(theme::sizes::TITLE_BAR_HEIGHT)
                .left_0()
                .right_0()
                .bottom_0()
                .flex()
                .flex_col()
                .overflow_hidden()
                .bg(background)
                .occlude()
                .track_focus(&self.onboarding.focus)
                .key_context("Onboarding")
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| this.onboarding_key(event, window, cx)))
                .child(landscape)
                .child(backdrop::copy_fade(cx))
                .child(header)
                .child(body)
                .into_any_element(),
        )
    }
}
