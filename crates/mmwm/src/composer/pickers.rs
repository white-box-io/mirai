//! The composer's two pickers. Left: provider logo, model and effort (on a thread), or the account a new chat
//! starts on (Home). Right: shield and the session's access mode.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::{Sizable as _, h_flex};
use gpui_kit::*;
use hub::HubCall;

use crate::MmwmWindow;
use crate::look;

/// What the left pill shows and offers.
struct ModelChoice {
    provider: String,
    label: String,
    effort: Option<String>,
    /// (id, name, checked)
    models: Vec<(String, String, bool)>,
    efforts: Vec<(String, bool)>,
    /// Home only: (account id, name, checked).
    accounts: Vec<(String, String, bool)>,
}

/// What the right pill shows and offers: (mode id, name, checked).
struct AccessChoice {
    label: String,
    modes: Vec<(String, String, bool)>,
}

fn pill(id: &'static str, leading: AnyElement, label: String, hint: Option<String>, cx: &App) -> Button {
    Button::new(id).ghost().small().child(
        h_flex()
            .gap(px(6.))
            .items_center()
            .child(leading)
            .child(div().text_size(px(13.)).font_weight(FontWeight::MEDIUM).text_color(look::ink(cx)).child(label))
            .children(hint.map(|hint| div().text_size(px(13.)).text_color(look::muted(cx)).child(hint)))
            .child(ui::mirai_icon("chevron-down").size(px(12.)).text_color(look::muted(cx))),
    )
}

impl MmwmWindow {
    fn model_choice(&self) -> ModelChoice {
        let hub = self.hub.read();
        if let Some(thread) = self.page().thread_id().and_then(|thread_id| hub.thread(thread_id)) {
            let current_model = thread.wanted_model.clone().or_else(|| thread.model.clone()).unwrap_or_default();
            let model_name = thread.models.iter().find(|(id, _)| *id == current_model).map(|(_, name)| name.clone()).unwrap_or_else(|| current_model.clone());
            let current_effort = thread.wanted_effort.clone().or_else(|| thread.effort.clone());
            return ModelChoice {
                provider: hub.pool.agent(thread.agent_index).spec.provider.clone(),
                label: if model_name.is_empty() { hub.agent_name(thread.agent_index) } else { model_name },
                models: thread.models.iter().map(|(id, name)| (id.clone(), name.clone(), *id == current_model)).collect(),
                efforts: thread.efforts.iter().map(|effort| (effort.clone(), Some(effort) == current_effort.as_ref())).collect(),
                effort: current_effort,
                accounts: Vec::new(),
            };
        }
        let chosen = self.home_agent.as_deref().and_then(|agent_id| hub.pool.index_of(agent_id)).unwrap_or(hub.default_agent);
        let accounts = hub
            .pool
            .all_agents()
            .iter()
            .enumerate()
            .filter(|(_, slot)| !slot.hidden.load(std::sync::atomic::Ordering::Relaxed))
            .map(|(index, slot)| (slot.spec.id.clone(), slot.spec.display_name.clone(), index == chosen))
            .collect();
        let (provider, label) = if chosen < hub.pool.agent_count() { (hub.pool.agent(chosen).spec.provider.clone(), hub.agent_name(chosen)) } else { (String::new(), "Default account".into()) };
        ModelChoice { provider, label, effort: None, models: Vec::new(), efforts: Vec::new(), accounts }
    }

    fn access_choice(&self) -> AccessChoice {
        let hub = self.hub.read();
        let Some(thread) = self.page().thread_id().and_then(|thread_id| hub.thread(thread_id)) else {
            return AccessChoice { label: "Default access".into(), modes: Vec::new() };
        };
        let current = thread.current_mode.clone().unwrap_or_default();
        let label = thread.modes.iter().find(|mode| mode.id == current).map(|mode| mode.name.clone()).unwrap_or_else(|| "Default access".into());
        AccessChoice { label, modes: thread.modes.iter().map(|mode| (mode.id.clone(), mode.name.clone(), mode.id == current)).collect() }
    }

    pub(super) fn render_model_picker(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let choice = self.model_choice();
        let logo = if choice.provider.is_empty() { div().into_any_element() } else { ui::brand_icon(&choice.provider, px(14.), cx.theme()) };
        let thread_id = self.page().thread_id().map(String::from);
        let view = cx.entity();
        let ModelChoice { label, effort, models, efforts, accounts, .. } = choice;
        pill("mmwm-model", logo, label, effort, cx).dropdown_menu(move |menu, _, _| {
            let mut menu = menu;
            if !accounts.is_empty() {
                menu = menu.label("Start on");
                for (agent_id, name, checked) in &accounts {
                    let (view, agent_id) = (view.clone(), agent_id.clone());
                    menu = menu.item(PopupMenuItem::new(name.clone()).checked(*checked).on_click(move |_, _, cx| {
                        view.update(cx, |this, cx| {
                            this.home_agent = Some(agent_id.clone());
                            cx.notify();
                        })
                    }));
                }
            }
            if let Some(thread_id) = &thread_id {
                menu = model_items(menu, &view, thread_id, &models, &efforts);
            }
            ui::picker_menu(menu)
        })
    }

    pub(super) fn render_access_picker(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let AccessChoice { label, modes } = self.access_choice();
        let shield = ui::mirai_icon("shield").size(px(14.)).text_color(look::muted(cx)).into_any_element();
        let thread_id = self.page().thread_id().map(String::from);
        let hub = self.hub.clone();
        pill("mmwm-access", shield, label, None, cx).dropdown_menu(move |menu, _, _| {
            let mut menu = menu;
            if modes.is_empty() {
                menu = menu.label("This agent has one access mode");
            }
            for (mode_id, name, checked) in &modes {
                let (hub, mode_id, thread_id) = (hub.clone(), mode_id.clone(), thread_id.clone());
                menu = menu.item(PopupMenuItem::new(name.clone()).checked(*checked).on_click(move |_, _, _| {
                    if let Some(thread_id) = &thread_id {
                        hub.send(HubCall::ThreadSetMode { thread_id: thread_id.clone(), mode_id: mode_id.clone() });
                    }
                }));
            }
            ui::picker_menu(menu)
        })
    }
}

/// "Model" and "Effort" sections for a thread.
fn model_items(mut menu: PopupMenu, view: &Entity<MmwmWindow>, thread_id: &str, models: &[(String, String, bool)], efforts: &[(String, bool)]) -> PopupMenu {
    if models.is_empty() {
        menu = menu.label("Models load when the session opens");
    } else {
        menu = menu.label("Model");
    }
    for (model_id, name, checked) in models {
        let (view, model, thread_id) = (view.clone(), model_id.clone(), thread_id.to_string());
        menu = menu.item(PopupMenuItem::new(name.clone()).checked(*checked).on_click(move |_, _, cx| view.read(cx).hub.send(HubCall::ThreadSetModel { thread_id: thread_id.clone(), model: model.clone() })));
    }
    if !efforts.is_empty() {
        menu = menu.separator().label("Effort");
    }
    for (effort, checked) in efforts {
        let (view, effort, thread_id) = (view.clone(), effort.clone(), thread_id.to_string());
        menu = menu.item(PopupMenuItem::new(effort.clone()).checked(*checked).on_click(move |_, _, cx| view.read(cx).hub.send(HubCall::ThreadSetEffort { thread_id: thread_id.clone(), effort: effort.clone() })));
    }
    menu
}
