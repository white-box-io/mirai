//! "UI is writing · Gemini 4 · 12s": one row under the last post for each member whose turn is running.
//! It goes when the member's post lands.

use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::*;
use team::Team;
use ui::kit::team_avatar::team_avatar as avatar;
use ui::kit::team_pieces::{team_tones, typing_dots};

use super::model_label;
use crate::MiraiWindow;

/// "12s", "3m 4s".
pub(super) fn elapsed_label(seconds: u64) -> String {
    if seconds < 60 { format!("{seconds}s") } else { format!("{}m {}s", seconds / 60, seconds % 60) }
}

impl MiraiWindow {
    pub(super) fn render_typing_rows(&self, team: &Team, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let tones = team_tones(cx);
        let writing: Vec<(String, f32, String)> = {
            let hub = self.hub.read();
            team.active_members()
                .filter_map(|member| {
                    let thread = hub.thread(&member.thread_id).filter(|thread| thread.is_busy())?;
                    let seconds = thread.turn_started.map(|started| started.elapsed().as_secs()).unwrap_or(0);
                    let model = model_label(&hub, member);
                    let meta = [model, elapsed_label(seconds)].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" · ");
                    Some((member.name.clone(), member.hue, meta))
                })
                .collect()
        };
        writing
            .into_iter()
            .map(|(name, hue, meta)| {
                h_flex()
                    .w_full()
                    .gap(px(10.))
                    .items_center()
                    .child(avatar(&name, hue, px(28.), cx))
                    .child(typing_dots(cx))
                    .child(div().text_size(ui::kit::scale::TypeStyle::Small.size(cx)).text_color(theme.muted_foreground).child(format!("{name} is writing")))
                    .child(div().font_family(theme.mono_font_family.clone()).text_size(ui::kit::scale::TypeStyle::Caption.size(cx)).text_color(tones.faint).child(meta))
                    .into_any_element()
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn elapsed_reads_in_seconds_then_minutes() {
        assert_eq!(super::elapsed_label(12), "12s");
        assert_eq!(super::elapsed_label(184), "3m 4s");
    }
}
