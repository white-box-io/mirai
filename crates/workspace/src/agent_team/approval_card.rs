//! "Leader wants to add Tester": the request card in the room, with Approve and Decline while it waits.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::*;
use hub::HubCall;
use team::RequestStatus;

use ui::kit::team_avatar::team_avatar as avatar;
use super::colors::hue_of;
use crate::MiraiWindow;

pub(super) struct Request<'a> {
    pub team: &'a team::Team,
    pub post: &'a team::RoomPost,
    pub name: &'a str,
    pub role: &'a str,
    pub task: &'a str,
    pub status: RequestStatus,
}

impl MiraiWindow {
    pub(super) fn render_approval_card(&self, request: Request<'_>, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let mono = theme.mono_font_family.clone();
        let post_id = request.post.id;
        let team_id = request.team.id.clone();
        let answer = move |approve: bool| {
            let team_id = team_id.clone();
            move |this: &mut MiraiWindow, _: &ClickEvent, _: &mut Window, _: &mut Context<MiraiWindow>| {
                agent::sounds::play(if approve { agent::sounds::Sound::Confirm } else { agent::sounds::Sound::Cancelled });
                this.hub.send(HubCall::TeamAnswer { team_id: team_id.clone(), post_id, approve });
            }
        };
        let footer = match request.status {
            RequestStatus::Waiting => h_flex()
                .gap_2()
                .child(Button::new(SharedString::from(format!("team-approve-{post_id}"))).primary().label("Approve").on_click(cx.listener(answer(true))))
                .child(Button::new(SharedString::from(format!("team-decline-{post_id}"))).outline().label("Decline").on_click(cx.listener(answer(false))))
                .into_any_element(),
            RequestStatus::Approved => status_word("approved", theme.success, mono.clone()),
            RequestStatus::Declined => status_word("declined", theme.muted_foreground, mono.clone()),
        };
        let detail = if request.task.is_empty() { request.role.to_string() } else { format!("{} · {}", request.role, request.task) };
        ui::kit::card::card_surface(cx)
            .w_full()
            .px(px(12.))
            .py(px(10.))
            .child(
                v_flex()
                    .gap(px(8.))
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(avatar(&request.post.from, hue_of(request.team, &request.post.from), px(20.), cx))
                            .child(div().text_size(ui::kit::scale::TypeStyle::Body.size(cx)).font_weight(FontWeight::SEMIBOLD).child(format!("{} wants to add {}", request.post.from, request.name))),
                    )
                    .child(div().text_size(ui::kit::scale::TypeStyle::Body.size(cx)).text_color(theme.muted_foreground).line_clamp(3).child(detail))
                    .child(footer),
            )
            .into_any_element()
    }
}

fn status_word(word: &'static str, color: Hsla, mono: SharedString) -> AnyElement {
    div().font_family(mono).text_size(px(ui::kit::scale::TypeStyle::Caption.base_px())).text_color(color).child(word).into_any_element()
}
