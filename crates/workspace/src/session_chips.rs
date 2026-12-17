//! The worker message box model chip: provider logo, model name, effort bars.
//! The chip opens the three-column picker. Sizes come from `composer_kit`.

use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::MiraiWindow;
use crate::composer_kit;
use crate::thread_view::ThreadSnapshot;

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

/// The single model + effort pill: logo, model name, effort word in mono xs, chevron.
fn model_pill_content(provider: &str, model: String, loading: bool, effort: Option<&str>, theme: &gpui_kit::component::theme::Theme) -> Div {
    let mark = if loading { ui::spinner(theme.muted_foreground).into_any_element() } else { composer_kit::provider_mark(provider, theme) };
    h_flex()
        .min_w_0()
        .gap(px(6.))
        .items_center()
        .text_size(px(14.))
        .when(!composer_kit::is_compact(), |row| row.child(mark))
        .child(div().min_w_0().truncate().text_color(theme.foreground).child(model))
        .when_some(effort, |row, effort| {
            row.child(div().flex_none().font_family(theme.mono_font_family.clone()).text_xs().text_color(theme.muted_foreground).child(effort.to_lowercase()))
        })
        .child(ui::mirai_icon("chevron-down").text_color(theme.muted_foreground))
}

impl MiraiWindow {
    /// The model + effort chip. It opens the picker, which also holds account and thinking level.
    pub(crate) fn render_session_controls(&self, thread: &ThreadSnapshot, cx: &App) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let account_name = short_account_name(&thread.agent_name);
        // "Loading" only while a session is really opening; an old thread without a session shows its saved model.
        let loading = thread.models.is_empty() && thread.session_opening && !thread.needs_sign_in;
        let model_name = thread
            .models
            .iter()
            .find(|(id, _)| Some(id) == thread.model.as_ref())
            .map(|(id, name)| model_label(&thread.provider, id, name))
            .or_else(|| thread.model.as_deref().map(|id| model_label(&thread.provider, id, id)))
            .unwrap_or_else(|| "Model".into());
        // A known model name stays visible while the session opens; only the spinner shows the wait.
        let shown_model = match (thread.needs_sign_in, loading && thread.model.is_none()) {
            (true, _) => "Sign in".to_string(),
            (false, true) => "Loading".to_string(),
            (false, false) => model_name.clone(),
        };
        let tooltip = if thread.needs_sign_in { format!("{account_name} · sign in needed") } else { format!("{account_name} · {}", thread.model.as_deref().unwrap_or(&model_name)) };
        let effort_word = (!loading && !thread.efforts.is_empty()).then_some(thread.effort.as_deref()).flatten();
        let content = model_pill_content(&thread.provider, shown_model, loading, effort_word, &theme);
        let chip = composer_kit::pill("model-pill", true, &theme).child(content).tooltip(tooltip);
        // The merged model + effort pill is the one that gives way in a narrow panel.
        let model_popover = crate::model_picker::model_picker_popover("model-picker", chip, self.hub.clone(), thread.id.clone());
        vec![div().min_w_0().flex_shrink(1.).overflow_hidden().child(model_popover).into_any_element()]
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
