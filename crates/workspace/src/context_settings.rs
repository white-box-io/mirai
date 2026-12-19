//! Settings → Models and defaults → Context: one off switch for each token-saving feature, and the outline size.

use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::v_flex;
use gpui_kit::*;
use ui::kit::settings::{settings_card, settings_section};

use crate::settings_view::setting_row;
use crate::MiraiWindow;

pub(crate) fn budget_slider_state(cx: &mut App) -> Entity<SliderState> {
    let min = agent::context_prefs::MIN_REPO_MAP_BUDGET as f32;
    let max = agent::context_prefs::MAX_REPO_MAP_BUDGET as f32;
    let state = cx.new(|_| SliderState::new().min(min).max(max).step(100.).default_value(agent::context_prefs::repo_map_budget() as f32));
    cx.subscribe(&state, |_, event: &SliderEvent, _| {
        if let SliderEvent::Release(value) = event {
            agent::context_prefs::set_repo_map_budget(value.end().round() as u32);
        }
    })
    .detach();
    state
}

pub(crate) fn trim_limit_slider_state(cx: &mut App) -> Entity<SliderState> {
    let min = agent::context_prefs::MIN_TOOL_OUTPUT_TOKENS as f32;
    let max = agent::context_prefs::MAX_TOOL_OUTPUT_TOKENS as f32;
    let state = cx.new(|_| SliderState::new().min(min).max(max).step(100.).default_value(agent::context_prefs::tool_output_max_tokens() as f32));
    cx.subscribe(&state, |_, event: &SliderEvent, _| {
        if let SliderEvent::Release(value) = event {
            agent::context_prefs::set_tool_output_max_tokens(value.end().round() as u32);
        }
    })
    .detach();
    state
}

pub(crate) fn compact_threshold_slider_state(cx: &mut App) -> Entity<SliderState> {
    let min = agent::context_prefs::MIN_COMPACT_PERCENT as f32;
    let max = agent::context_prefs::MAX_COMPACT_PERCENT as f32;
    let state = cx.new(|_| SliderState::new().min(min).max(max).step(1.).default_value(agent::context_prefs::compact_threshold_percent() as f32));
    cx.subscribe(&state, |_, event: &SliderEvent, _| {
        if let SliderEvent::Release(value) = event {
            agent::context_prefs::set_compact_threshold_percent(value.end().round() as u32);
        }
    })
    .detach();
    state
}

pub(crate) fn check_rounds_slider_state(cx: &mut App) -> Entity<SliderState> {
    let max = agent::context_prefs::MAX_CHECK_FIX_ROUNDS as f32;
    let state = cx.new(|_| SliderState::new().min(1.).max(max).step(1.).default_value(agent::context_prefs::check_fix_rounds() as f32));
    cx.subscribe(&state, |_, event: &SliderEvent, _| {
        if let SliderEvent::Release(value) = event {
            agent::context_prefs::set_check_fix_rounds(value.end().round() as u32);
        }
    })
    .detach();
    state
}

impl MiraiWindow {
    pub(crate) fn render_token_saving_section(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let outline_switch = Switch::new("context-outline").checked(agent::context_prefs::repo_map_enabled()).on_click(cx.listener(|_, on: &bool, _, cx| {
            agent::sounds::play(agent::sounds::Sound::Toggle);
            agent::context_prefs::set_repo_map_enabled(*on);
            cx.notify();
        }));
        let budget = agent::context_prefs::repo_map_budget();
        let budget_slider = div().w(px(160.)).min_w(px(100.)).child(Slider::new(&self.settings_inputs.repo_map_budget));
        let delta_switch = Switch::new("context-delta").checked(agent::context_prefs::delta_enabled()).on_click(cx.listener(|_, on: &bool, _, cx| {
            agent::sounds::play(agent::sounds::Sound::Toggle);
            agent::context_prefs::set_delta_enabled(*on);
            cx.notify();
        }));
        let trim_switch = Switch::new("context-trim").checked(agent::context_prefs::tool_output_trim_enabled()).on_click(cx.listener(|_, on: &bool, _, cx| {
            agent::sounds::play(agent::sounds::Sound::Toggle);
            agent::context_prefs::set_tool_output_trim_enabled(*on);
            cx.notify();
        }));
        let shorten_switch = Switch::new("context-shorten").checked(agent::context_prefs::shorten_output_enabled()).on_click(cx.listener(|_, on: &bool, _, cx| {
            agent::sounds::play(agent::sounds::Sound::Toggle);
            agent::context_prefs::set_shorten_output_enabled(*on);
            cx.notify();
        }));
        let trim_limit = agent::context_prefs::tool_output_max_tokens();
        let trim_slider = div().w(px(160.)).min_w(px(100.)).child(Slider::new(&self.settings_inputs.trim_limit));
        let compact_percent = agent::context_prefs::compact_threshold_percent();
        let compact_slider = div().w(px(160.)).min_w(px(100.)).child(Slider::new(&self.settings_inputs.compact_threshold));
        let cache_switch = Switch::new("context-answer-cache").checked(agent::context_prefs::answer_cache_enabled()).on_click(cx.listener(|_, on: &bool, _, cx| {
            agent::sounds::play(agent::sounds::Sound::Toggle);
            agent::context_prefs::set_answer_cache_enabled(*on);
            cx.notify();
        }));
        let checks_switch = Switch::new("context-project-checks").checked(agent::context_prefs::project_checks_enabled()).on_click(cx.listener(|_, on: &bool, _, cx| {
            agent::sounds::play(agent::sounds::Sound::Toggle);
            agent::context_prefs::set_project_checks_enabled(*on);
            cx.notify();
        }));
        let check_rounds = agent::context_prefs::check_fix_rounds();
        let check_rounds_slider = div().w(px(160.)).min_w(px(100.)).child(Slider::new(&self.settings_inputs.check_rounds));
        let lessons_switch = Switch::new("context-project-lessons").checked(agent::context_prefs::project_lessons_enabled()).on_click(cx.listener(|_, on: &bool, _, cx| {
            agent::sounds::play(agent::sounds::Sound::Toggle);
            agent::context_prefs::set_project_lessons_enabled(*on);
            cx.notify();
        }));
        let brain_switch = Switch::new("context-project-brain").checked(agent::context_prefs::brain_enabled()).on_click(cx.listener(|_, on: &bool, _, cx| {
            agent::sounds::play(agent::sounds::Sound::Toggle);
            agent::context_prefs::set_brain_enabled(*on);
            cx.notify();
        }));
        let rows = vec![
            setting_row(
                "Project brain for agents",
                "Every agent gets the mirai-brain tools, Mirai's brain-first rules and the project's brain map, and their reads and edits feed the brain and the Brain tab. New threads follow the switch.",
                brain_switch,
                cx,
            ),
            setting_row("Attach project outline to new threads", "A short list of files and functions sent with a thread's first message. A hint only; agents still read files before editing.", outline_switch, cx),
            setting_row("Outline size", &format!("{budget} tokens (500 to 4000)."), budget_slider, cx),
            setting_row("Send changes of re-attached files", "A file attached again goes out as a diff or as unchanged, only when the agent saw it in full in this session.", delta_switch, cx),
            setting_row("Trim long query results", "Long SQL results from Mirai's tools are cut down; the full text stays available to the agent. Files, diffs and code are never trimmed.", trim_switch, cx),
            setting_row("Shorten command output", "Build, test and git output is made shorter before an agent reads it. Errors and warnings are kept; the full text stays available to the agent.", shorten_switch, cx),
            setting_row("Trim limit", &format!("{trim_limit} tokens (500 to 8000). Longer results are cut."), trim_slider, cx),
            setting_row("Offer to compact at", &format!("{compact_percent}% of the context window (50 to 95). For agents with their own /compact, a banner above the message box offers Compact."), compact_slider, cx),
            setting_row("Reuse answers to read-only questions", "A thread's first message that only reads files gets the saved answer if the prompt, model and every file it read are unchanged. Marked \"Cached answer\", with Run again. Off by default.", cache_switch, cx),
            setting_row("Run project checks after a turn", "When a turn changed files, the project's checks (Settings → Projects → Checks) run on this computer. A failing check is sent back to the thread. Each project can switch them off.", checks_switch, cx),
            setting_row("Fix rounds", &format!("{check_rounds} (1 to 5). After that many fix requests the thread stops and shows what still fails."), check_rounds_slider, cx),
            setting_row("Add project lessons to new threads", "A new thread's first message starts with the project's best lessons (pinned first, then most used; at most 10 lines). Manage them in Settings → Projects → Lessons.", lessons_switch, cx),
        ];
        v_flex().child(settings_section("Context", "Ways to save tokens. Each can be switched off.", settings_card(rows, cx), cx))
    }
}
