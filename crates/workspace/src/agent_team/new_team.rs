//! "New team" as a tab (Figma frame 21): start from a template (5 built in, yours, or Blank) or build below — the
//! leader and its model, the helpers with theirs, and how the team grows. No task box: Start team turns this tab
//! into the team's leader thread with its room open, and the team waits for your first message there.

mod role_row;
mod template_card;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::InputState;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use hub::{HubCall, HubHandle};
use std::rc::Rc;
use team::{Growth, MemberSpec, TeamTemplate, TemplateRole};
use ui::kit::team_pieces::{OnSegment, segmented, team_tones};

use super::icon;
use crate::{MiraiWindow, NoticeExt as _};

/// The "New team" thread tab's id; like "New terminal" it is never a stored thread and never saved.
pub(crate) const NEW_TEAM_TAB: &str = "team-new";

pub(crate) fn is_new_team_tab(thread_id: &str) -> bool {
    thread_id == NEW_TEAM_TAB
}

/// One role in the form: the leader or a helper.
pub(super) struct RoleRow {
    pub name: Entity<InputState>,
    pub role: Entity<InputState>,
    /// "" = the best free account.
    pub agent_id: String,
    /// "" = the account's default model.
    pub model: String,
    /// "" = the account's default thinking level.
    pub effort: String,
}

pub(crate) struct NewTeamPage {
    mirai: WeakEntity<MiraiWindow>,
    hub: HubHandle,
    templates: Vec<TeamTemplate>,
    /// The template card picked; None = Blank.
    picked: Option<usize>,
    leader: RoleRow,
    helpers: Vec<RoleRow>,
    growth: Growth,
    max_size: usize,
    /// "Save as template" asks for a name here.
    template_name: Option<Entity<InputState>>,
}

fn saved_growth_and_size() -> (Growth, usize) {
    let preferences = agent::store::load_preferences();
    (Growth::from_label(&preferences.team_growth), preferences.team_max_size.map_or(team::DEFAULT_MAX_SIZE, usize::from))
}

fn input(value: &str, placeholder: &'static str, window: &mut Window, cx: &mut Context<NewTeamPage>) -> Entity<InputState> {
    let value = value.to_string();
    let state = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder).default_value(value));
    cx.observe(&state, |_, _, cx| cx.notify()).detach();
    state
}

impl NewTeamPage {
    fn new(mirai: WeakEntity<MiraiWindow>, hub: HubHandle, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (growth, max_size) = saved_growth_and_size();
        let leader = RoleRow { name: input("Leader", "Name", window, cx), role: input("Leader", "Role", window, cx), agent_id: String::new(), model: String::new(), effort: String::new() };
        let mut page = Self { mirai, hub, templates: hub::team_templates(), picked: None, leader, helpers: Vec::new(), growth, max_size, template_name: None };
        page.pick_template(Some(0), window, cx);
        page
    }

    /// Fills the form from a template (None = Blank: just the leader).
    fn pick_template(&mut self, index: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        self.picked = index;
        let template = index.and_then(|index| self.templates.get(index)).cloned().unwrap_or_default();
        self.leader.agent_id = template.leader_agent.clone().unwrap_or_default();
        self.leader.model = template.leader_model.clone().unwrap_or_default();
        self.helpers = template.helpers.iter().take(self.max_size.saturating_sub(1)).map(|helper| self.row_from(helper, window, cx)).collect();
        cx.notify();
    }

    fn row_from(&self, helper: &TemplateRole, window: &mut Window, cx: &mut Context<Self>) -> RoleRow {
        RoleRow {
            name: input(&helper.name, "Name, e.g. API", window, cx),
            role: input(&helper.role, "Role, e.g. Backend", window, cx),
            agent_id: helper.agent_id.clone().unwrap_or_default(),
            model: helper.model.clone().unwrap_or_default(),
            effort: String::new(),
        }
    }

    fn add_helper(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.helpers.len() + 1 >= self.max_size {
            return;
        }
        let row = self.row_from(&TemplateRole::default(), window, cx);
        self.helpers.push(row);
        cx.notify();
    }

    fn helper_specs(&self, cx: &App) -> Vec<TemplateRole> {
        self.helpers
            .iter()
            .map(|row| TemplateRole {
                name: row.name.read(cx).value().trim().to_string(),
                role: row.role.read(cx).value().trim().to_string(),
                agent_id: Some(row.agent_id.clone()).filter(|id| !id.is_empty()),
                model: Some(row.model.clone()).filter(|model| !model.is_empty()),
            })
            .filter(|role| !role.name.is_empty() || !role.role.is_empty())
            .collect()
    }

    fn start(&mut self, cx: &mut Context<Self>) {
        // Same order and filter as helper_specs, so each spec takes its own row's thinking level.
        let efforts: Vec<String> = self
            .helpers
            .iter()
            .filter(|row| !row.name.read(cx).value().trim().is_empty() || !row.role.read(cx).value().trim().is_empty())
            .map(|row| row.effort.clone())
            .collect();
        let members: Vec<MemberSpec> = self
            .helper_specs(cx)
            .into_iter()
            .zip(efforts)
            .map(|(role, effort)| MemberSpec {
                name: if role.name.is_empty() { role.role.clone() } else { role.name },
                role: role.role,
                agent_id: role.agent_id,
                model: role.model,
                effort: Some(effort).filter(|effort| !effort.is_empty()),
                task: String::new(),
            })
            .collect();
        let call = HubCall::TeamStart {
            task: String::new(),
            cwd: None,
            leader_agent: Some(self.leader.agent_id.clone()).filter(|id| !id.is_empty()),
            leader_model: Some(self.leader.model.clone()).filter(|model| !model.is_empty()),
            leader_effort: Some(self.leader.effort.clone()).filter(|effort| !effort.is_empty()),
            members,
            growth: self.growth,
            max_size: self.max_size,
        };
        let _ = self.mirai.update(cx, |mirai, cx| mirai.start_team(call, cx));
    }

    fn ask_template_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.template_name.is_none() {
            let suggested = self.picked.and_then(|index| self.templates.get(index)).filter(|template| !template.built_in).map(|template| template.name.clone()).unwrap_or_default();
            self.template_name = Some(input(&suggested, "Template name", window, cx));
        }
        cx.notify();
    }

    fn save_template(&mut self, cx: &mut Context<Self>) {
        let Some(name) = self.template_name.as_ref().map(|field| field.read(cx).value().trim().to_string()).filter(|name| !name.is_empty()) else { return };
        let template = TeamTemplate {
            name: name.clone(),
            leader_agent: Some(self.leader.agent_id.clone()).filter(|id| !id.is_empty()),
            leader_model: Some(self.leader.model.clone()).filter(|model| !model.is_empty()),
            helpers: self.helper_specs(cx),
            built_in: false,
        };
        match hub::save_team_template(&template) {
            Ok(()) => {
                agent::sounds::play(agent::sounds::Sound::Confirm);
                self.templates = hub::team_templates();
                self.picked = self.templates.iter().position(|saved| !saved.built_in && saved.name == name);
                self.template_name = None;
            }
            Err(problem) => self.hub.read_notice(format!("could not save the template: {problem}")),
        }
        cx.notify();
    }

    fn render_growth(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let segments: Vec<(String, Option<String>)> = [Growth::AskFirst, Growth::Free].iter().map(|growth| (growth.label().to_string(), None)).collect();
        let active = if self.growth == Growth::Free { 1 } else { 0 };
        let view = cx.entity().downgrade();
        let on_select: OnSegment = Rc::new(move |index, _, cx| {
            let _ = view.update(cx, |this, cx| {
                this.growth = if index == 1 { Growth::Free } else { Growth::AskFirst };
                cx.notify();
            });
        });
        segmented("team-growth", &segments, active, on_select, cx)
    }

    fn render_footer(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let tones = team_tones(cx);
        let mirai = self.mirai.clone();
        let naming = self.template_name.clone().map(|field| {
            h_flex()
                .w_full()
                .gap(px(8.))
                .items_center()
                .child(div().flex_1().child(gpui_kit::component::input::Input::new(&field)))
                .child(Button::new("team-template-save").outline().label("Save").on_click(cx.listener(|this, _, _, cx| this.save_template(cx))))
                .child(Button::new("team-template-cancel").ghost().label("Cancel").on_click(cx.listener(|this, _, _, cx| {
                    this.template_name = None;
                    cx.notify();
                })))
        });
        v_flex()
            .w_full()
            .flex_none()
            .px(px(20.))
            .pb(px(16.))
            .gap(px(10.))
            .child(div().font_family(theme.mono_font_family.clone()).text_size(ui::kit::scale::TypeStyle::Caption.size(cx)).text_color(tones.faint).child("The team waits for your first message in the room."))
            .children(naming)
            .child(
                h_flex()
                    .w_full()
                    .gap(px(8.))
                    .items_center()
                    .child(Button::new("team-save-template").ghost().icon(ui::mirai_icon("save")).label("Save as template").on_click(cx.listener(|this, _, window, cx| this.ask_template_name(window, cx))))
                    .child(div().flex_1())
                    .child(Button::new("team-cancel").outline().label("Cancel").on_click(move |_, _, cx| {
                        let _ = mirai.update(cx, |mirai, cx| mirai.close_thread_tab(NEW_TEAM_TAB, cx));
                    }))
                    .child(ui::kit::composer::accent_button("team-start", "Start team", cx).on_click(cx.listener(|this, _, _, cx| this.start(cx)))),
            )
    }
}

fn section_label(text: &'static str, cx: &App) -> Div {
    div().text_size(ui::kit::scale::TypeStyle::Body.size(cx)).font_weight(FontWeight::MEDIUM).text_color(cx.theme().muted_foreground).child(text)
}

impl Render for NewTeamPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let tones = team_tones(cx);
        let mono = theme.mono_font_family.clone();
        let cards = self.render_template_cards(cx);
        let leader = self.render_role_row(None, cx);
        let helpers: Vec<AnyElement> = (0..self.helpers.len()).map(|index| self.render_role_row(Some(index), cx).into_any_element()).collect();
        let can_add = self.helpers.len() + 1 < self.max_size;
        let form = v_flex()
            .w_full()
            .max_w(ui::synara::CHAT_MAX_WIDTH)
            .mx_auto()
            .px(px(20.))
            .pt(px(16.))
            .pb(px(20.))
            .gap(px(10.))
            .child(div().text_size(ui::kit::scale::TypeStyle::Heading.size(cx)).font_weight(FontWeight::MEDIUM).child("New team"))
            .child(h_flex().w_full().items_baseline().child(section_label("Start from", cx)).child(div().flex_1()).child(div().font_family(mono.clone()).text_size(ui::kit::scale::TypeStyle::Caption.size(cx)).text_color(tones.faint).child("or build below")))
            .child(cards)
            .child(section_label("Leader", cx))
            .child(leader)
            .child(h_flex().w_full().items_baseline().child(section_label("Helpers", cx)).child(div().flex_1()).child(div().font_family(mono.clone()).text_size(ui::kit::scale::TypeStyle::Caption.size(cx)).text_color(tones.faint).child(format!("{} of {}", self.helpers.len(), self.max_size))))
            .children(helpers)
            .when(can_add, |form| {
                form.child(
                    h_flex()
                        .id("team-add-helper")
                        .gap(px(6.))
                        .py(px(4.))
                        .items_center()
                        .text_size(ui::kit::scale::TypeStyle::Body.size(cx))
                        .font_weight(FontWeight::MEDIUM)
                        .cursor_pointer()
                        .hover(|style| style.text_color(theme.muted_foreground))
                        .child(icon("plus", 14., theme.muted_foreground))
                        .child("Add helper")
                        .on_click(cx.listener(|this, _, window, cx| this.add_helper(window, cx))),
                )
            })
            .child(section_label("When the leader wants more helpers", cx))
            .child(self.render_growth(cx));
        v_flex().size_full().bg(::theme::palette(cx).panel).child(div().id("new-team-form").flex_1().min_h_0().overflow_y_scrollbar().child(form)).child(self.render_footer(cx))
    }
}

impl MiraiWindow {
    /// "+" → New team: opens (or shows) the New team tab.
    pub(crate) fn open_team_setup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.team_ui.new_team.is_none() {
            let (mirai, hub) = (cx.entity().downgrade(), self.hub.clone());
            self.team_ui.new_team = Some(cx.new(|cx| NewTeamPage::new(mirai, hub, window, cx)));
        }
        agent::sounds::play(agent::sounds::Sound::NewThread);
        self.open_thread(NEW_TEAM_TAB.to_string(), cx);
    }

    pub(crate) fn new_team_page_selected(&self) -> bool {
        self.selected_thread.as_deref().is_some_and(is_new_team_tab)
    }

    pub(crate) fn render_new_team_page(&self) -> Option<AnyElement> {
        self.team_ui.new_team.clone().map(|page| page.into_any_element())
    }

    /// The New team tab was closed: its form goes too.
    pub(crate) fn forget_new_team_page(&mut self) {
        self.team_ui.new_team = None;
    }

    /// Starts the team; the New team tab becomes its leader thread with the room open.
    pub(crate) fn start_team(&mut self, call: HubCall, cx: &mut Context<Self>) {
        agent::sounds::play(agent::sounds::Sound::NewThread);
        let hub = self.hub.clone();
        cx.spawn(async move |this, cx| {
            let Ok(answer) = hub.call(call).await else { return };
            let Some(thread_id) = answer.get("threadId").and_then(|id| id.as_str()).map(String::from) else {
                hub.read_notice(answer.get("error").and_then(|error| error.as_str()).unwrap_or("could not start the team").to_string());
                return;
            };
            let _ = this.update(cx, |this, cx| {
                match this.thread_tabs.iter().position(|id| is_new_team_tab(id)) {
                    Some(position) => this.thread_tabs[position] = thread_id.clone(),
                    None => this.thread_tabs.push(thread_id.clone()),
                }
                this.forget_new_team_page();
                this.open_thread(thread_id.clone(), cx);
                this.join_team_room(thread_id, cx);
            });
        })
        .detach();
    }
}
