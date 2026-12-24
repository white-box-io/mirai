//! Provider-specific hint in the composer control row: quota left (Codex reports it)
//! or "limit reached" (any provider that hit a limit). Nothing shows when there is nothing true to say.

use agent::quota::{Quota, QuotaWindow};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;

use crate::MiraiWindow;

fn window_label(window: &QuotaWindow) -> String {
    let used = window.used_percent.round() as u32;
    match window.window_minutes {
        Some(minutes) if minutes < 24 * 60 => format!("{}h {used}%", minutes / 60),
        Some(_) => format!("week {used}%"),
        None => format!("{used}%"),
    }
}

/// The text of the hint, or None when the agent reports nothing.
pub(crate) fn hint_text(quota: Option<&Quota>, limit_reset: Option<&str>) -> Option<String> {
    if let Some(reset) = limit_reset {
        return Some(if reset.is_empty() { "Limit reached".to_string() } else { format!("Limit reached · resets {reset}") });
    }
    let quota = quota?;
    let windows: Vec<String> = [&quota.primary, &quota.secondary].into_iter().flatten().map(window_label).collect();
    (!windows.is_empty()).then(|| windows.join(" · "))
}

impl MiraiWindow {
    /// The quota chip for the selected thread's account, if the agent gave any quota or limit news.
    pub(crate) fn render_quota_hint(&self, thread_id: &str, cx: &App) -> Option<AnyElement> {
        let theme = cx.theme().clone();
        let text = {
            let hub = self.hub.read();
            let thread = hub.thread(thread_id)?;
            let slot = hub.pool.agent(thread.agent_index);
            let status = slot.status.lock().unwrap();
            let limit_reset = status.limit.as_ref().map(|limit| limit.reset_at.as_str());
            hint_text(status.quota.as_ref(), limit_reset)?
        };
        let limited = text.starts_with("Limit");
        let color = if limited { theme.warning } else { theme.muted_foreground };
        Some(div().flex_none().whitespace_nowrap().text_size(ui::kit::scale::TypeStyle::Small.size(cx)).text_color(color).child(text).into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quota(primary: f32) -> Quota {
        Quota { primary: Some(QuotaWindow { used_percent: primary, window_minutes: Some(300), resets_at: None, credits_used: None, credits_limit: None }), secondary: None, plan: None, reached: false, checked_at: 0 }
    }

    #[::core::prelude::v1::test]
    fn shows_codex_window_percent() {
        assert_eq!(hint_text(Some(&quota(41.6)), None).as_deref(), Some("5h 42%"));
    }

    #[::core::prelude::v1::test]
    fn limit_wins_over_quota() {
        assert_eq!(hint_text(Some(&quota(100.0)), Some("2026-12-08")).as_deref(), Some("Limit reached · resets 2026-12-08"));
    }

    #[::core::prelude::v1::test]
    fn nothing_when_unknown() {
        assert_eq!(hint_text(None, None), None);
    }
}
