//! "New team": the task, the leader (account and model), optional starting members, and how the team grows.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState, Textarea, TextareaState};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Selectable as _, h_flex, v_flex};
use gpui_kit::*;
use hub::{HubCall, HubHandle};
use team::{Growth, MemberSpec};

use crate::drawer::Drawer;
use crate::todo_agent::{agent_options, model_options};
use crate::{MiraiWindow, NoticeExt as _};

struct StartingMember {
    role: Entity<InputState>,
    agent_id: String,
}

struct TeamSetup {
    mirai: WeakEntity<MiraiWindow>,
    hub: HubHandle,
    task: Entity<TextareaState>,
    agents: Vec<(String, String)>,
    leader_agent: String,
    leader_model: String,
    members: Vec<StartingMember>,
    growth: Growth,
    max_size: usize,
}

fn saved_growth_and_size() -> (Growth, usize) {
    let preferences = agent::store::load_preferences();
    let growth = Growth::from_label(&preferences.team_growth);
    (growth, preferences.team_max_size.map_or(team::DEFAULT_MAX_SIZE, usize::from))
}

fn label(text: &'static str, cx: &App) -> Div {
    div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).text_color(cx.theme().foreground).child(text)
}

impl TeamSetup {
    fn add_member(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.members.len() + 1 >= self.max_size {
            return;
        }
        let role = cx.new(|cx| InputState::new(window, cx).placeholder("Role, e.g. API or Tester"));
        self.members.push(StartingMember { role, agent_id: String::new() });
        cx.notify();
    }

    fn start(&mut self, cx: &mut Context<Self>) {
        let task = self.task.read(cx).value().trim().to_string();
        if task.is_empty() {
            return;
        }
        let members: Vec<MemberSpec> = self
            .members
            .iter()
            .map(|member| member.role.read(cx).value().trim().to_string())
            .zip(self.members.iter().map(|member| member.agent_id.clone()))
            .filter(|(role, _)| !role.is_empty())
            .map(|(role, agent_id)| MemberSpec { name: role.clone(), role, agent_id: Some(agent_id).filter(|id| !id.is_empty()), model: None, task: String::new() })
            .collect();
        let call = HubCall::TeamStart {
            task,
            cwd: None,
            leader_agent: Some(self.leader_agent.clone()).filter(|id| !id.is_empty()),
            leader_model: Some(self.leader_model.clone()).filter(|model| !model.is_empty()),
            members,
            growth: self.growth,
            max_size: self.max_size,
        };
        let _ = self.mirai.update(cx, |mirai, cx| mirai.start_team(call, cx));
    }

    fn agent_button(&self, id: SharedString, chosen: &str, cx: &mut Context<Self>, set: std::rc::Rc<dyn Fn(&mut Self, String)>) -> impl IntoElement + use<> {
        let name = self.agents.iter().find(|(agent_id, _)| agent_id == chosen).map(|(_, name)| name.clone()).unwrap_or_else(|| "Best free account".into());
        let (view, agents, chosen) = (cx.entity(), self.agents.clone(), chosen.to_string());
        Button::new(id).outline().label(name).dropdown_menu(move |menu, _, _| {
            let pick = |label: String, agent_id: String| {
                let (view, set) = (view.clone(), set.clone());
                let checked = agent_id == chosen;
                PopupMenuItem::new(label).checked(checked).on_click(move |_, _, cx| view.update(cx, |this, cx| {
                    set(this, agent_id.clone());
                    cx.notify();
                }))
            };
            let mut menu = ui::picker_menu(menu).item(pick("Best free account".into(), String::new()));
            for (agent_id, name) in &agents {
                menu = menu.item(pick(name.clone(), agent_id.clone()));
            }
            menu
        })
    }

    fn model_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let models = model_options(&self.hub, &self.leader_agent);
        let label = models.iter().find(|(id, _)| *id == self.leader_model).map(|(_, name)| name.clone()).unwrap_or_else(|| "Account default".into());
        let (view, chosen) = (cx.entity(), self.leader_model.clone());
        Button::new("team-leader-model").outline().label(label).disabled(self.leader_agent.is_empty()).dropdown_menu(move |menu, _, _| {
            let pick = |label: String, model: String| {
                let view = view.clone();
                PopupMenuItem::new(label).checked(model == chosen).on_click(move |_, _, cx| view.update(cx, |this, cx| { this.leader_model = model.clone(); cx.notify(); }))
            };
            let mut menu = ui::picker_menu(menu).item(pick("Account default".into(), String::new()));
            for (model_id, name) in &models {
                menu = menu.item(pick(name.clone(), model_id.clone()));
            }
            menu
        })
    }

    fn growth_choice(&self, growth: Growth, cx: &mut Context<Self>) -> Button {
        let id = if growth == Growth::AskFirst { "team-growth-ask" } else { "team-growth-free" };
        Button::new(id).outline().label(growth.label()).selected(self.growth == growth).on_click(cx.listener(move |this, _, _, cx| {
            this.growth = growth;
            cx.notify();
        }))
    }
}

impl Render for TeamSetup {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let mut member_rows = v_flex().gap_2();
        for index in 0..self.members.len() {
            let agent_id = self.members[index].agent_id.clone();
            let set_agent: std::rc::Rc<dyn Fn(&mut Self, String)> = std::rc::Rc::new(move |this: &mut Self, id: String| {
                if let Some(member) = this.members.get_mut(index) {
                    member.agent_id = id;
                }
            });
            let agent = self.agent_button(SharedString::from(format!("team-member-agent-{index}")), &agent_id, cx, set_agent);
            member_rows = member_rows.child(h_flex().gap_2().items_center().child(div().flex_1().min_w_0().child(Input::new(&self.members[index].role))).child(agent));
        }
        let can_add = self.members.len() + 1 < self.max_size.min(8);
        let set_leader: std::rc::Rc<dyn Fn(&mut Self, String)> = std::rc::Rc::new(|this: &mut Self, id: String| {
            this.leader_agent = id;
            this.leader_model.clear();
        });
        v_flex()
            .id("team-setup")
            .size_full()
            .p_4()
            .gap_4()
            .overflow_y_scrollbar()
            .child(v_flex().gap_1().child(label("Task", cx)).child(Textarea::new(&self.task)))
            .child(v_flex().gap_1().child(label("Leader", cx)).child(h_flex().gap_2().child(self.agent_button("team-leader-agent".into(), &self.leader_agent.clone(), cx, set_leader)).child(self.model_button(cx))))
            .child(
                v_flex()
                    .gap_1()
                    .child(label("Starting members", cx))
                    .child(div().text_size(px(12.)).text_color(theme.muted_foreground).child("Optional. The leader can add more as the work needs them."))
                    .child(member_rows)
                    .child(Button::new("team-add-member").ghost().label("+ Add member").disabled(!can_add).on_click(cx.listener(|this, _, window, cx| this.add_member(window, cx)))),
            )
            .child(
                v_flex()
                    .gap_1()
                    .child(label("Team growth", cx))
                    .child(h_flex().gap_2().child(self.growth_choice(Growth::AskFirst, cx)).child(self.growth_choice(Growth::Free, cx)))
                    .child(div().font_family(theme.mono_font_family.clone()).text_size(px(11.)).text_color(theme.muted_foreground).child(format!("max {} members", self.max_size))),
            )
    }
}

struct TeamSetupFooter {
    view: Entity<TeamSetup>,
    mirai: WeakEntity<MiraiWindow>,
    _view_subscription: Subscription,
}

impl Render for TeamSetupFooter {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let has_task = !self.view.read(cx).task.read(cx).value().trim().is_empty();
        let (view, mirai) = (self.view.clone(), self.mirai.clone());
        h_flex()
            .size_full()
            .px_4()
            .gap_2()
            .items_center()
            .justify_end()
            .child(Button::new("team-cancel").outline().label("Cancel").on_click(move |_, _, cx| {
                let _ = mirai.update(cx, |mirai, cx| mirai.close_drawer(cx));
            }))
            .child(Button::new("team-start").primary().label("Start team").disabled(!has_task).on_click(move |_, _, cx| view.update(cx, |view, cx| view.start(cx))))
    }
}

impl MiraiWindow {
    pub(crate) fn open_team_setup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (growth, max_size) = saved_growth_and_size();
        let (mirai, hub) = (cx.entity().downgrade(), self.hub.clone());
        let agents = agent_options(&self.hub);
        let task = cx.new(|cx| TextareaState::new(window, cx).rows(4).placeholder("What should the team do?"));
        let view = cx.new(|cx| {
            cx.observe(&task, |_, _, cx| cx.notify()).detach();
            TeamSetup { mirai: mirai.clone(), hub, task, agents, leader_agent: String::new(), leader_model: String::new(), members: Vec::new(), growth, max_size }
        });
        let footer = cx.new(|cx| TeamSetupFooter { view: view.clone(), mirai, _view_subscription: cx.observe(&view, |_, _, cx| cx.notify()) });
        let drawer = Drawer::new("New team".into(), "A leader and helpers who talk in a team room".into(), view.into(), cx).footer(footer.into());
        self.open_drawer(drawer, window, cx);
    }

    /// Starts the team and opens its leader thread.
    pub(crate) fn start_team(&mut self, call: HubCall, cx: &mut Context<Self>) {
        self.close_drawer(cx);
        agent::sounds::play(agent::sounds::Sound::NewThread);
        let hub = self.hub.clone();
        cx.spawn(async move |this, cx| {
            let Ok(answer) = hub.call(call).await else { return };
            let Some(thread_id) = answer.get("threadId").and_then(|id| id.as_str()).map(String::from) else {
                hub.read_notice(answer.get("error").and_then(|error| error.as_str()).unwrap_or("could not start the team").to_string());
                return;
            };
            let _ = this.update(cx, |this, cx| this.open_thread(thread_id, cx));
        })
        .detach();
    }
}
