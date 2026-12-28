//! The team room on the message box's strip: the members' faces (five at most, then +N), how the team is doing,
//! and one button that opens the room. Flat, like the folder and branch beside it (design "Team room in message box").

use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::*;

use super::{TeamSummary, summary_line};
use crate::MiraiWindow;

/// Faces shown before "+N".
const FACES: usize = 5;

/// The short state after the faces: "1 waiting" when someone waits for you, "2 new", "2 talking" or "3 idle".
fn team_note(summary: &TeamSummary) -> String {
    if summary.waits_for_you > 0 {
        return format!("{} waiting", summary.waits_for_you);
    }
    if summary.unseen > 0 {
        return format!("{} new", summary.unseen);
    }
    if summary.paused {
        return "paused".to_string();
    }
    if summary.talking > 0 { format!("{} talking", summary.talking) } else { format!("{} idle", summary.members.len()) }
}

impl MiraiWindow {
    pub(crate) fn render_team_strip_item(&self, summary: &TeamSummary, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = theme::palette(cx);
        let text = palette.bezel_text;
        let leader_thread_id = summary.leader_thread_id.clone();
        let shown: Vec<(String, f32)> = summary.members.iter().take(FACES).cloned().collect();
        let more = summary.members.len().saturating_sub(FACES);
        let faces = ui::kit::team_avatar::team_avatar_stack(&shown, px(18.), px(6.), palette.bezel_from, cx);
        let small = ui::synara::ui_sm_size(cx);
        let open = move |this: &mut MiraiWindow, _: &ClickEvent, _: &mut Window, cx: &mut Context<MiraiWindow>| this.join_team_room(leader_thread_id.clone(), cx);
        h_flex()
            .id("strip-team")
            .flex_none()
            .gap(px(8.))
            .items_center()
            .pr(px(2.))
            .cursor_pointer()
            .tooltip({
                // The full picture on hover: who is talking, who waits for you, tokens used.
                let detail = SharedString::from(format!("Team room · {}", summary_line(summary)));
                move |window, cx| Tooltip::new(detail.clone()).build(window, cx)
            })
            .on_click(cx.listener(open.clone()))
            .child(faces)
            .children((more > 0).then(|| div().text_size(small).text_color(text.opacity(0.75)).child(format!("+{more}"))))
            .children((summary.waits_for_you > 0).then(|| div().size(px(6.)).rounded_full().bg(text)))
            .child(div().font_family(cx.theme().mono_font_family.clone()).text_size(small).text_color(text.opacity(0.65)).child(team_note(summary)))
            .child(div().size(px(22.)).flex().items_center().justify_center().rounded(ui::kit::tokens::radius_md()).text_color(text).hover(|style| style.bg(gpui_kit::white().opacity(0.12))).child(ui::mirai_icon("arrow-right")))
    }
}
