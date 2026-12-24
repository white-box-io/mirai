//! "Start from": the template cards in a three-wide grid (164×59, radius 4): the name and a round face stack of its
//! roles. The picked card is tinted. Blank (a plus and "Blank") is last.

use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ui::kit::team_avatar::team_avatar_stack as avatar_stack;
use ui::kit::team_pieces::team_tones;

use super::NewTeamPage;
use crate::agent_team::icon;

const PER_ROW: usize = 3;

impl NewTeamPage {
    pub(super) fn render_template_cards(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let tones = team_tones(cx);
        let card = |id: SharedString, picked: bool| {
            v_flex()
                .id(id)
                .flex_1()
                .min_w_0()
                .h(px(59.))
                .px(px(12.))
                .py(px(8.))
                .gap(px(6.))
                .justify_center()
                .rounded(ui::kit::tokens::radius_md())
                .border_1()
                .border_color(if picked { tones.accent } else { tones.line })
                .when(picked, |card| card.bg(tones.accent_soft))
                .cursor_pointer()
                .hover(|style| style.border_color(tones.faint))
        };
        let mut cards: Vec<AnyElement> = self
            .templates
            .iter()
            .enumerate()
            .map(|(index, template)| {
                let faces: Vec<(String, f32)> = std::iter::once(("Leader".to_string(), team::hue_for_member(0)))
                    .chain(template.helpers.iter().enumerate().map(|(position, helper)| (helper.name.clone(), team::hue_for_member(position + 1))))
                    .collect();
                card(SharedString::from(format!("team-template-{index}")), self.picked == Some(index))
                    .child(div().truncate().text_size(ui::kit::scale::TypeStyle::Small.size(cx)).font_weight(FontWeight::SEMIBOLD).child(template.name.clone()))
                    .child(avatar_stack(&faces, px(18.), px(5.), theme.background, cx))
                    .on_click(cx.listener(move |this, _, window, cx| this.pick_template(Some(index), window, cx)))
                    .into_any_element()
            })
            .collect();
        cards.push(
            card("team-template-blank".into(), self.picked.is_none())
                .child(h_flex().gap(px(8.)).items_center().child(icon("plus", 14., theme.foreground)).child(div().text_size(ui::kit::scale::TypeStyle::Small.size(cx)).font_weight(FontWeight::SEMIBOLD).child(team::BLANK_TEMPLATE)))
                .on_click(cx.listener(|this, _, window, cx| this.pick_template(None, window, cx)))
                .into_any_element(),
        );
        let mut grid = v_flex().w_full().gap(px(10.));
        let mut cards = cards.into_iter().peekable();
        while cards.peek().is_some() {
            let mut row = h_flex().w_full().gap(px(10.));
            let mut placed = 0;
            for card in cards.by_ref().take(PER_ROW) {
                row = row.child(card);
                placed += 1;
            }
            for _ in placed..PER_ROW {
                row = row.child(div().flex_1());
            }
            grid = grid.child(row);
        }
        grid
    }
}
