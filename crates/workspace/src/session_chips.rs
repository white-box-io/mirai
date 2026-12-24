//! The worker message box model chip: provider logo, model name, effort bars.
//! The chip opens the three-column picker. Sizes come from `composer_kit`.

use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::MiraiWindow;
use crate::composer_kit;
use crate::model_picker::Target;
use crate::thread_view::ThreadSnapshot;
use mmwm::OnDraftPick;
use mmwm::data::draft_choice::DraftChoice;

/// `opencode/deepseek-v4.1-flash-free` → `deepseek-v4.1-flash-free`; the full id stays in the tooltip.
pub(crate) fn short_model_name(model: Option<&str>) -> Option<String> {
    model.map(display_model_name)
}

/// `OpenCode 05 · me@mail.com/deepseek-v4.1-flash-free` → `deepseek-v4.1-flash-free`.
/// Some providers put the account in the model name; the pill and menu show the model only.
pub(crate) fn display_model_name(name: &str) -> String {
    let after_account = name.rsplit(" · ").next().unwrap_or(name);
    after_account.rsplit('/').next().unwrap_or(after_account).trim().to_string()
}

/// For `mirai-opencode`, one instance serves multiple accounts (`cloudflare-01/...`, `nvidia-2/...`),
/// so keep the leading provider/account segment visible in the pill and picker.
pub(crate) fn model_label(provider: &str, model_id: &str, name: &str) -> String {
    let short = display_model_name(name);
    if provider == "mirai-opencode" {
        if let Some((account, _)) = model_id.split_once('/') {
            return format!("{account} · {short}");
        }
    }
    short
}

/// `alankar.jadhav@gmail.com` stays out of the pill; the account name is enough there.
pub(crate) fn short_account_name(display_name: &str) -> String {
    display_name.split(" · ").next().unwrap_or(display_name).to_string()
}

/// The single model + effort pill: logo, model name, the thinking level as a small block of dots.
fn model_pill_content(provider: &str, model: String, loading: bool, effort: Option<(usize, usize)>, theme: &gpui_kit::component::theme::Theme) -> Div {
    let mark = if loading { ui::spinner(theme.muted_foreground).into_any_element() } else { composer_kit::provider_mark(provider, theme) };
    h_flex()
        .min_w_0()
        .gap(px(8.))
        .items_center()
        .text_size(px(ui::kit::scale::TypeStyle::Body.base_px()))
        .when(!composer_kit::is_compact(), |row| row.child(mark))
        .child(div().min_w_0().truncate().text_color(theme.foreground).child(model))
        .when_some(effort, |row, (level, levels)| row.child(crate::model_picker::effort_dots(level, levels, theme.foreground)))
}

/// What the model chip shows, copied out of the thread (or the new thread's choice).
pub(crate) struct ChipFacts<'a> {
    pub target: Target,
    pub agent_name: &'a str,
    pub provider: &'a str,
    pub models: &'a [(String, String)],
    pub model: Option<&'a str>,
    pub efforts: &'a [String],
    pub effort: Option<&'a str>,
    pub session_opening: bool,
    pub needs_sign_in: bool,
}

/// The model + effort chip that opens the three-column picker. `id` keeps two windows' pickers apart.
pub(crate) fn model_chip(id: &'static str, facts: ChipFacts, hub: hub::HubHandle, theme: &gpui_kit::component::theme::Theme) -> AnyElement {
    let account_name = short_account_name(facts.agent_name);
    // "Loading" only while a session is really opening; an old thread without a session shows its saved model.
    let loading = facts.models.is_empty() && facts.session_opening && !facts.needs_sign_in;
    let model_name = facts
        .models
        .iter()
        .find(|(id, _)| Some(id.as_str()) == facts.model)
        .map(|(id, name)| model_label(facts.provider, id, name))
        .or_else(|| facts.model.map(|id| model_label(facts.provider, id, id)))
        .unwrap_or_else(|| "Model".into());
    // A known model name stays visible while the session opens; only the spinner shows the wait.
    let shown_model = match (facts.needs_sign_in, loading && facts.model.is_none()) {
        (true, _) => "Sign in".to_string(),
        (false, true) => "Loading".to_string(),
        (false, false) => model_name.clone(),
    };
    let tooltip = if facts.needs_sign_in { format!("{account_name} · sign in needed") } else { format!("{account_name} · {}", facts.model.unwrap_or(&model_name)) };
    let level = facts.efforts.iter().position(|level| Some(level.as_str()) == facts.effort).filter(|_| !loading);
    let effort = level.map(|level| (level, facts.efforts.len()));
    let content = model_pill_content(facts.provider, shown_model, loading, effort, theme);
    let chip = composer_kit::pill(SharedString::from(format!("{id}-pill")), true, theme).child(content).tooltip(tooltip);
    // The merged model + effort pill is the one that gives way in a narrow panel.
    let model_popover = crate::model_picker::model_picker_popover(id, chip, hub, facts.target);
    div().min_w_0().flex_shrink(1.).overflow_hidden().child(model_popover).into_any_element()
}

/// The same chip for any thread, read from the hub: multi work mode's composer uses it.
pub(crate) fn model_chip_for_thread(id: &'static str, hub: &hub::HubHandle, thread_id: &str, cx: &App) -> AnyElement {
    let theme = cx.theme().clone();
    let owned = {
        let state = hub.read();
        state.thread(thread_id).map(|thread| {
            let slot = state.pool.agent(thread.agent_index);
            let needs_sign_in = crate::sign_in_needed::thread_needs_sign_in(thread, &slot);
            (
                slot.spec.display_name.clone(),
                slot.spec.provider.clone(),
                thread.models.clone(),
                thread.model.clone().or_else(|| thread.wanted_model.clone()),
                thread.efforts.clone(),
                thread.effort.clone(),
                thread.session_opening,
                needs_sign_in,
            )
        })
    };
    let Some((agent_name, provider, models, model, efforts, effort, session_opening, needs_sign_in)) = owned else { return div().into_any_element() };
    let target = Target::Thread(thread_id.to_string());
    let facts = ChipFacts { target, agent_name: &agent_name, provider: &provider, models: &models, model: model.as_deref(), efforts: &efforts, effort: effort.as_deref(), session_opening, needs_sign_in };
    model_chip(id, facts, hub.clone(), &theme)
}

/// The same chip before the thread exists: the account, model and thinking a new thread starts on.
pub(crate) fn model_chip_for_draft(id: &'static str, hub: &hub::HubHandle, choice: DraftChoice, on_pick: OnDraftPick, cx: &App) -> AnyElement {
    let theme = cx.theme().clone();
    let (agent_id, agent_name, provider, needs_sign_in) = {
        let state = hub.read();
        let agent_index = choice.agent_id.as_deref().and_then(|agent_id| state.pool.index_of(agent_id)).unwrap_or(state.default_agent);
        let slot = state.pool.agent(agent_index);
        (slot.spec.id.clone(), slot.spec.display_name.clone(), slot.spec.provider.clone(), crate::sign_in_needed::slot_needs_sign_in(&slot))
    };
    // The account's last known lists, so the chip can name the picked model and thinking level.
    let cached = agent::model_cache::lookup(&agent_id).unwrap_or_default();
    let (model, effort) = (choice.model.clone(), choice.effort.clone());
    let target = Target::Draft { choice, on_pick };
    // Without a picked model the chip names the account, as the new thread has no model of its own yet.
    let shown_model = model.clone().or_else(|| Some(short_account_name(&agent_name)));
    let facts = ChipFacts { target, agent_name: &agent_name, provider: &provider, models: &cached.models, model: shown_model.as_deref(), efforts: &cached.efforts, effort: effort.as_deref(), session_opening: false, needs_sign_in };
    model_chip(id, facts, hub.clone(), &theme)
}

impl MiraiWindow {
    /// The model + effort chip. It opens the picker, which also holds account and thinking level.
    pub(crate) fn render_session_controls(&self, thread: &ThreadSnapshot, cx: &App) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let facts = ChipFacts {
            target: Target::Thread(thread.id.clone()),
            agent_name: &thread.agent_name,
            provider: &thread.provider,
            models: &thread.models,
            model: thread.model.as_deref(),
            efforts: &thread.efforts,
            effort: thread.effort.as_deref(),
            session_opening: thread.session_opening,
            needs_sign_in: thread.needs_sign_in,
        };
        vec![model_chip("model-picker", facts, self.hub.clone(), &theme)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat_pickers::capitalized;

    #[::core::prelude::v1::test]
    fn pill_names_stay_short() {
        assert_eq!(short_account_name("OpenCode 02 · alankar@example.com"), "OpenCode 02");
        assert_eq!(short_model_name(Some("opencode/deepseek-v4.1-flash-free")).as_deref(), Some("deepseek-v4.1-flash-free"));
        assert_eq!(display_model_name("OpenCode 05 · me@example.com/deepseek-v4.1-flash-free"), "deepseek-v4.1-flash-free");
        assert_eq!(display_model_name("claude-haiku-4.5"), "claude-haiku-4.5");
        assert_eq!(model_label("mirai-opencode", "nvidia-2/nvidia/nemotron-3.5-lightning:free", "nemotron-3.5-lightning:free"), "nvidia-2 · nemotron-3.5-lightning:free");
        assert_eq!(model_label("opencode", "opencode/deepseek-v4.1-flash-free", "deepseek-v4.1-flash-free"), "deepseek-v4.1-flash-free");
        assert_eq!(capitalized("low"), "Low");
    }
}
