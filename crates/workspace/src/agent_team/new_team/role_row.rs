//! One role row (radius 4, bordered): the face, the name in its colour with the role in mono under it, and the
//! model dropdown (account and model, picked here only; after the start the leader manages it). Helpers get an ×.

use gpui_kit::component::button::Button;
use gpui_kit::component::input::Input;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit::*;
use ui::kit::team_avatar::{member_colors, team_avatar as avatar};
use ui::kit::team_pieces::team_tones;

use super::NewTeamPage;
use crate::agent_team::icon;
use crate::todo_agent::{agent_options, model_options};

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
            .child(div().text_size(ui::kit::scale::TypeStyle::Title.size(cx)).font_weight(FontWeight::SEMIBOLD).text_color(colors.name).child(Input::new(&row.name).appearance(false).with_size(gpui_kit::component::Size::Small)))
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
        let accounts = agent_options(&self.hub);
        let choices: Vec<(String, String, String)> = accounts
            .iter()
            .flat_map(|(agent_id, account)| {
                let models = model_options(&self.hub, agent_id);
                std::iter::once((agent_id.clone(), String::new(), format!("{account} · default"))).chain(models.into_iter().map(move |(model_id, model)| (agent_id.clone(), model_id, format!("{account} · {model}"))))
            })
            .collect();
        let label = if row.model.is_empty() {
            accounts.iter().find(|(agent_id, _)| *agent_id == row.agent_id).map(|(_, account)| account.clone()).unwrap_or_else(|| "Best free".into())
        } else {
            model_options(&self.hub, &row.agent_id).into_iter().find(|(model_id, _)| *model_id == row.model).map(|(_, model)| model).unwrap_or_else(|| row.model.clone())
        };
        let (view, picked) = (cx.entity(), (row.agent_id.clone(), row.model.clone()));
        let id = SharedString::from(format!("team-role-model-{}", helper.map_or("leader".to_string(), |index| index.to_string())));
        Button::new(id).outline().small().label(label).dropdown_menu(move |menu, _, _| {
            let pick = |label: String, agent_id: String, model: String| {
                let view = view.clone();
                let checked = picked == (agent_id.clone(), model.clone());
                PopupMenuItem::new(label).checked(checked).on_click(move |_, _, cx| {
                    view.update(cx, |this, cx| {
                        let row = match helper {
                            Some(index) => this.helpers.get_mut(index),
                            None => Some(&mut this.leader),
                        };
                        if let Some(row) = row {
                            row.agent_id = agent_id.clone();
                            row.model = model.clone();
                        }
                        cx.notify();
                    })
                })
            };
            let mut menu = ui::picker_menu(menu).item(pick("Best free account".into(), String::new(), String::new()));
            for (agent_id, model, label) in &choices {
                menu = menu.item(pick(label.clone(), agent_id.clone(), model.clone()));
            }
            menu
        })
    }
}

use gpui_kit::prelude::FluentBuilder as _;
