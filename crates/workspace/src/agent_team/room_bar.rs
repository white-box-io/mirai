//! The team room bar above a leader thread's composer: who is in the team, what they are doing, and Join chat.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::*;

use ui::kit::team_avatar::team_avatar_stack as avatar_stack;
use super::{TeamSummary, summary_line};
use crate::MiraiWindow;

impl MiraiWindow {
    pub(crate) fn render_team_bar(&self, summary: &TeamSummary, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let leader_thread_id = summary.leader_thread_id.clone();
        let join_label = if summary.unseen > 0 { format!("Join chat · {} new", summary.unseen) } else { "Join chat".to_string() };
        let stack = avatar_stack(&summary.members, px(26.), px(8.), theme.background, cx);
        let card = ui::kit::card::card_surface(cx)
            .w_full()
            .px(px(12.))
            .py(px(10.))
            .child(
                h_flex()
                    .w_full()
                    .gap(px(10.))
                    .items_center()
                    .child(stack)
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(div().text_size(ui::kit::scale::TypeStyle::Body.size(cx)).font_weight(FontWeight::SEMIBOLD).child("Team room"))
                            .child(div().truncate().font_family(theme.mono_font_family.clone()).text_size(ui::kit::scale::TypeStyle::Caption.size(cx)).text_color(theme.muted_foreground).child(summary_line(summary))),
                    )
                    .child(Button::new("team-join").primary().label(join_label).on_click(cx.listener(move |this, _, _, cx| this.join_team_room(leader_thread_id.clone(), cx)))),
            );
        div().w_full().px_4().pt_2().child(div().w_full().max_w(ui::synara::CHAT_MAX_WIDTH).mx_auto().mb(px(-6.)).child(card))
    }
}
