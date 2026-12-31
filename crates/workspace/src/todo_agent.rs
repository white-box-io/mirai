//! The Todo page's "Send to agent" choice: which account and model, remembered per project.

use agent::store::TodoAgentChoice;
use agent::todos::project_key;
use gpui_kit::component::button::Button;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::Sizable as _;
use gpui_kit::*;
use hub::HubHandle;
use ui::kit::tokens;

use crate::todo_view::TodoView;

pub(crate) fn saved_choice(folder: &str) -> TodoAgentChoice {
    agent::store::load_preferences().todo_agent_choice.get(&project_key(folder)).cloned().unwrap_or_default()
}

/// (id, name) of every account a task can start on.
pub(crate) fn agent_options(hub: &HubHandle) -> Vec<(String, String)> {
    let rows = hub.read().agent_rows();
    let text = |row: &serde_json::Value, key: &str| row.get(key).and_then(|value| value.as_str()).unwrap_or_default().to_string();
    rows.iter()
        .filter(|row| !row.get("terminal_only").and_then(|value| value.as_bool()).unwrap_or(false) && !row.get("hidden").and_then(|value| value.as_bool()).unwrap_or(false))
        .map(|row| (text(row, "id"), text(row, "name")))
        .collect()
}

/// (id, name) of the models threads on this account offered so far.
pub(crate) fn model_options(hub: &HubHandle, agent_id: &str) -> Vec<(String, String)> {
    if agent_id.is_empty() {
        return Vec::new();
    }
    let hub = hub.read();
    let mut models: Vec<(String, String)> = Vec::new();
    for thread in hub.threads.iter().filter(|thread| hub.pool.agent(thread.agent_index).spec.id == agent_id) {
        for model in &thread.models {
            if !models.iter().any(|(id, _)| *id == model.0) {
                models.push(model.clone());
            }
        }
    }
    models
}

/// Every account's models in one pass over the threads, in account order: (agent id, account, [(model id, model)]).
pub(crate) fn all_model_options(hub: &HubHandle) -> Vec<(String, String, Vec<(String, String)>)> {
    let accounts = agent_options(hub);
    let hub = hub.read();
    let mut by_agent: std::collections::HashMap<String, Vec<(String, String)>> = std::collections::HashMap::new();
    for thread in hub.threads.iter() {
        if thread.models.is_empty() {
            continue;
        }
        let models = by_agent.entry(hub.pool.agent(thread.agent_index).spec.id.clone()).or_default();
        for model in &thread.models {
            if !models.iter().any(|(id, _)| *id == model.0) {
                models.push(model.clone());
            }
        }
    }
    accounts
        .into_iter()
        .map(|(agent_id, account)| {
            let models = by_agent.remove(&agent_id).unwrap_or_default();
            (agent_id, account, models)
        })
        .collect()
}

impl TodoView {
    fn save_choice(&mut self, choice: TodoAgentChoice, cx: &mut Context<Self>) {
        let mut preferences = agent::store::load_preferences();
        preferences.todo_agent_choice.insert(project_key(&self.folder), choice.clone());
        agent::store::save_preferences(&preferences);
        self.agent_choice = choice;
        cx.notify();
    }

    pub(crate) fn render_agent_choice(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity();
        let agents = agent_options(&self.hub);
        let models = model_options(&self.hub, &self.agent_choice.agent_id);
        let current = self.agent_choice.clone();
        let tooltip = if current.agent_id.is_empty() { "Agent: auto".to_string() } else { format!("Agent: {}", current.agent_id) };
        Button::new("todo-agent-choice").outline().small().icon(ui::mirai_icon("chevron-down").size(tokens::ICON_14)).tooltip(tooltip).dropdown_menu(move |menu, _, _| {
            let pick = |label: String, checked: bool, choice: TodoAgentChoice| {
                let view = view.clone();
                PopupMenuItem::new(label).checked(checked).on_click(move |_, _, cx| view.update(cx, |this, cx| this.save_choice(choice.clone(), cx)))
            };
            let mut menu = ui::picker_menu(menu).label("Agent").item(pick("Auto".into(), current.agent_id.is_empty(), TodoAgentChoice::default()));
            for (id, name) in &agents {
                menu = menu.item(pick(name.clone(), *id == current.agent_id, TodoAgentChoice { agent_id: id.clone(), model: String::new() }));
            }
            if !current.agent_id.is_empty() {
                menu = menu.separator().label("Model").item(pick("Account default".into(), current.model.is_empty(), TodoAgentChoice { agent_id: current.agent_id.clone(), model: String::new() }));
                for (id, name) in &models {
                    menu = menu.item(pick(name.clone(), *id == current.model, TodoAgentChoice { agent_id: current.agent_id.clone(), model: id.clone() }));
                }
            }
            menu
        })
    }
}
