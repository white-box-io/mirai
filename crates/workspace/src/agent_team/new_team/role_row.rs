//! One role row (radius 4, bordered): the face, the name in its colour with the role in mono under it, and the
//! model dropdown (account and model, picked here only; after the start the leader manages it). Helpers get an ×.

use gpui_kit::component::button::Button;
use gpui_kit::component::input::Input;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit::*;
use ui::kit::team_avatar::{member_colors, team_avatar as avatar};
use ui::kit::team_pieces::team_tones;

use super::NewTeamPage;
use crate::agent_team::icon;
use crate::todo_agent::{agent_options, model_options};
use mmwm::data::draft_choice::DraftChoice;

impl NewTeamPage {
    /// `helper` None = the leader row.
    pub(super) fn render_role_row(&self, helper: Option<usize>, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let tones = team_tones(cx);
        let row = match helper {
            Some(index) => &self.helpers[index],
            None => &self.leader,
        };
        let name = row.name.read(cx).value().to_string();
        let hue = team::hue_for_member(helper.map_or(0, |index| index + 1));
        let colors = member_colors(hue, cx);
        let shown_name = if name.trim().is_empty() { "Helper".to_string() } else { name.clone() };
        let names = v_flex()
            .flex_1()
            .min_w_0()
            .child(div().text_size(ui::kit::scale::TypeStyle::Title.size(cx)).font_weight(FontWeight::MEDIUM).text_color(colors.name).child(Input::new(&row.name).appearance(false).with_size(gpui_kit::component::Size::Small)))
            .when(helper.is_some(), |column| {
                column.child(div().font_family(theme.mono_font_family.clone()).text_size(ui::kit::scale::TypeStyle::Caption.size(cx)).text_color(tones.faint).child(Input::new(&row.role).appearance(false).with_size(gpui_kit::component::Size::XSmall)))
            });
        let remove = helper.map(|index| {
            div()
                .id(SharedString::from(format!("team-helper-remove-{index}")))
                .flex_none()
                .cursor_pointer()
                .child(icon("close", 14., theme.muted_foreground))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if index < this.helpers.len() {
                        this.helpers.remove(index);
                    }
                    cx.notify();
                }))
        });
        h_flex()
            .w_full()
            .min_h(px(42.))
            .px(px(12.))
            .py(px(6.))
            .gap(px(10.))
            .items_center()
            .rounded(ui::kit::tokens::radius_md())
            .border_1()
            .border_color(tones.line)
            .child(avatar(&shown_name, hue, px(28.), cx))
            .child(names)
            .child(self.model_button(helper, cx))
            .children(remove)
    }

    /// "Sonnet 5.5 ⌄": every account's models; the label is the model, else the account, else "Best free".
    fn model_button(&self, helper: Option<usize>, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let row = match helper {
            Some(index) => &self.helpers[index],
            None => &self.leader,
        };
        // Only the label is worked out on every draw; the full list is built when the menu opens.
        let label = if row.agent_id.is_empty() {
            "Best free".to_string()
        } else if row.model.is_empty() {
            agent_options(&self.hub).into_iter().find(|(agent_id, _)| *agent_id == row.agent_id).map(|(_, account)| account).unwrap_or_else(|| "Best free".into())
        } else {
            model_options(&self.hub, &row.agent_id).into_iter().find(|(model_id, _)| *model_id == row.model).map(|(_, model)| model).unwrap_or_else(|| row.model.clone())
        };
        // Provider, account, model and thinking level, in the same picker as the message box.
        let label = if row.effort.is_empty() { label } else { format!("{label} · {}", crate::chat_pickers::capitalized(&row.effort)) };
        let choice = DraftChoice {
            agent_id: Some(row.agent_id.clone()).filter(|id| !id.is_empty()),
            model: Some(row.model.clone()).filter(|model| !model.is_empty()),
            effort: Some(row.effort.clone()).filter(|effort| !effort.is_empty()),
        };
        let view = cx.entity();
        let on_pick: mmwm::OnDraftPick = std::rc::Rc::new(move |choice: DraftChoice, cx: &mut App| {
            view.update(cx, |this, cx| {
                let row = match helper {
                    Some(index) => this.helpers.get_mut(index),
                    None => Some(&mut this.leader),
                };
                if let Some(row) = row {
                    row.agent_id = choice.agent_id.clone().unwrap_or_default();
                    row.model = choice.model.clone().unwrap_or_default();
                    row.effort = choice.effort.clone().unwrap_or_default();
                }
                cx.notify();
            })
        });
        let key = helper.map_or("leader".to_string(), |index| index.to_string());
        let trigger = Button::new(SharedString::from(format!("team-role-model-{key}"))).ghost().small().label(label).icon(ui::mirai_icon("chevron-down").size(ui::kit::tokens::ICON_14));
        crate::model_picker::team_role_picker_popover(SharedString::from(format!("team-role-picker-{key}")), trigger, self.hub.clone(), choice, on_pick)
    }
}

use gpui_kit::prelude::FluentBuilder as _;
