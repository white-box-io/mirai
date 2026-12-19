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
    ]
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
