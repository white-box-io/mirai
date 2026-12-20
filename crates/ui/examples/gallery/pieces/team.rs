//! Agent team pieces from `ui::kit::team_avatar`: faces with their OKLCH colours, and the overlapping stack.

use crate::catalog::{Piece, Shared};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;

const GROUP: &str = "Agent team";

/// The design's sample team: Leader 45, API 245, UI 310, You 150, Tester 95.
fn sample_team() -> Vec<(String, f32)> {
    [("Leader", 45.), ("API", 245.), ("UI", 310.), ("You", 150.), ("Tester", 95.)].iter().map(|(name, hue)| (name.to_string(), *hue)).collect()
}

pub fn pieces() -> Vec<Piece> {
    vec![
        Piece::new("Team faces", GROUP, "ui::kit::team_avatar: 28 px faces with name colours.", faces).search_words("avatar agent team member face"),
        Piece::new("Face stack", GROUP, "ui::kit::team_avatar_stack: 26 px, 8 px overlap (room bar) and 22 px, 6 px (room header).", stacks).search_words("avatar stack team"),
        Piece::new("Room tabs", GROUP, "ui::kit::team_pieces::segmented: Chat · Plan · Notes · Changes N in the room head.", tabs).search_words("segmented tabs team room"),
        Piece::new("Soft tags", GROUP, "ui::kit::team_pieces::soft_tag: review severities, fixed width 84.", tags).search_words("tag severity review must should"),
        Piece::new("Event row", GROUP, "ui::kit::team_pieces::event_row: hand-off, approval and conflict rows between hairlines.", events).search_words("event hairline handoff conflict"),
        Piece::new("Tree lines", GROUP, "ui::kit::team_pieces::tree_line and elbow_row: file lists, findings, plan steps and replies.", trees).search_words("tree line elbow replies"),
        Piece::new("Typing dots", GROUP, "ui::kit::team_pieces::typing_dots: the live typing pill, 37×17.", typing).search_words("typing dots writing"),
    ]
}

fn tabs(_: &Shared, _: &mut Window, cx: &mut App) -> AnyElement {
    let segments = vec![("Chat".to_string(), None), ("Plan".to_string(), None), ("Notes".to_string(), None), ("Changes".to_string(), Some("60".to_string()))];
    let on_select: ui::kit::team_pieces::OnSegment = std::rc::Rc::new(|_, _, _| {});
    ui::kit::team_pieces::segmented("gallery-room-tabs", &segments, 0, on_select, cx).into_any_element()
}

fn tags(_: &Shared, _: &mut Window, cx: &mut App) -> AnyElement {
    let tones = ui::kit::team_pieces::team_tones(cx);
    super::row()
        .child(ui::kit::team_pieces::soft_tag("Must fix", tones.bad, tones.bad_soft))
        .child(ui::kit::team_pieces::soft_tag("Should fix", tones.warn, tones.warn_soft))
        .child(ui::kit::team_pieces::soft_tag("Looks good", tones.ok, tones.ok_soft))
        .into_any_element()
}

fn events(_: &Shared, _: &mut Window, cx: &mut App) -> AnyElement {
    let theme = cx.theme();
    let block = gpui_kit::component::v_flex()
        .items_center()
        .child(div().text_size(px(13.)).child("API released auth/session.ts"))
        .child(div().font_family(theme.mono_font_family.clone()).text_size(px(11.)).text_color(theme.success).child("UI resumed · no overlap"));
    div().w(px(480.)).child(ui::kit::team_pieces::event_row(block, cx)).into_any_element()
}

fn trees(_: &Shared, _: &mut Window, cx: &mut App) -> AnyElement {
    let line = |text: &str| div().py(px(4.)).text_size(px(13.)).child(text.to_string()).into_any_element();
    let plain = ui::kit::team_pieces::tree_line(vec![line("src/auth/login_form.tsx"), line("src/auth/use_session.ts"), line("3 more")], cx);
    let replies = gpui_kit::component::v_flex()
        .child(ui::kit::team_pieces::elbow_row(line("UI: which status code?"), false, px(14.), cx))
        .child(ui::kit::team_pieces::elbow_row(line("API: 401 refresh_expired"), true, px(14.), cx));
    super::stack().child(div().w(px(320.)).child(plain)).child(div().w(px(320.)).child(replies)).into_any_element()
}

fn typing(_: &Shared, _: &mut Window, cx: &mut App) -> AnyElement {
    super::row().child(ui::kit::team_pieces::typing_dots(cx)).child(div().text_size(px(12.)).child("UI is writing")).into_any_element()
}

fn faces(_: &Shared, _: &mut Window, cx: &mut App) -> AnyElement {
    let mut row = super::row();
    for (name, hue) in sample_team() {
        let colors = ui::kit::team_avatar::member_colors(hue, cx);
        row = row.child(
            gpui_kit::component::v_flex()
                .gap_1()
                .items_center()
                .child(ui::kit::team_avatar::team_avatar(&name, hue, px(28.), cx))
                .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).text_color(colors.name).child(name)),
        );
    }
    row.into_any_element()
}

fn stacks(_: &Shared, _: &mut Window, cx: &mut App) -> AnyElement {
    let edge = cx.theme().background;
    super::stack()
        .child(ui::kit::team_avatar::team_avatar_stack(&sample_team(), px(26.), px(8.), edge, cx))
        .child(ui::kit::team_avatar::team_avatar_stack(&sample_team(), px(22.), px(6.), edge, cx))
        .into_any_element()
}
