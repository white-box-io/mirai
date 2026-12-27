//! Settings → Models and defaults → Smart routing: the switch, the strong account, the final review and the cost order.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{Disableable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::*;
use serde_json::Value;
use ui::kit::settings::{settings_card, settings_section};

use crate::MiraiWindow;
use crate::accounts_view::provider_label;
use crate::settings_kit::CONTROL_HEIGHT;
use crate::settings_view::setting_row;

impl MiraiWindow {
    /// (id, name) of every account that can be the strong one.
    fn strong_account_choices(&self) -> Vec<(String, String)> {
        let text = |row: &Value, key: &str| row.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
        self.hub.read().agent_rows().iter().filter(|row| row.get("provider").and_then(Value::as_str) != Some("kaggle")).map(|row| (text(row, "id"), text(row, "name"))).collect()
    }

    fn render_strong_picker(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let choices = self.strong_account_choices();
        let current_id = agent::routing_prefs::strong_account();
        let current_name = choices.iter().find(|(id, _)| *id == current_id).map(|(_, name)| name.clone()).unwrap_or_else(|| "None".to_string());
        let view = cx.entity();
        Button::new("routing-strong-picker").outline().h(CONTROL_HEIGHT).label(current_name).dropdown_caret(true).dropdown_menu(move |menu, _, _| {
            let mut menu = ui::picker_menu(menu);
            let mut options = vec![(String::new(), "None".to_string())];
            options.extend(choices.clone());
            for (account_id, name) in options {
                let view = view.clone();
                let checked = account_id == current_id;
                menu = menu.item(PopupMenuItem::new(name).checked(checked).on_click(move |_, _, cx| {
                    agent::routing_prefs::set_strong_account(&account_id);
                    view.update(cx, |_, cx| cx.notify());
                }));
            }
            menu
        })
    }

    fn render_cost_order_row(&self, position: usize, count: usize, provider: &str, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (up_provider, down_provider) = (provider.to_string(), provider.to_string());
        let move_button = |id: &'static str, icon: &'static str, label: &'static str, disabled: bool| Button::new((id, position)).ghost().with_size(CONTROL_HEIGHT).icon(ui::mirai_icon(icon)).tooltip(label).disabled(disabled);
        h_flex()
            .gap_1()
            .child(move_button("routing-order-up", "arrow-up", "Cheaper", position == 0).on_click(cx.listener(move |_, _, _, cx| {
                agent::routing_prefs::set_cost_order(agent::routing_prefs::moved_in_order(&agent::routing_prefs::cost_order(), &up_provider, true));
                cx.notify();
            })))
            .child(move_button("routing-order-down", "arrow-down", "Dearer", position + 1 == count).on_click(cx.listener(move |_, _, _, cx| {
                agent::routing_prefs::set_cost_order(agent::routing_prefs::moved_in_order(&agent::routing_prefs::cost_order(), &down_provider, false));
                cx.notify();
            })))
    }

    pub(crate) fn render_routing_section(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let routing_switch = Switch::new("routing-enabled").checked(agent::routing_prefs::smart_routing_enabled()).on_click(cx.listener(|_, on: &bool, _, cx| {
            agent::sounds::play(agent::sounds::Sound::Toggle);
            agent::routing_prefs::set_smart_routing_enabled(*on);
            cx.notify();
        }));
        let review_switch = Switch::new("routing-review").checked(agent::routing_prefs::review_final_enabled()).on_click(cx.listener(|_, on: &bool, _, cx| {
            agent::sounds::play(agent::sounds::Sound::Toggle);
            agent::routing_prefs::set_review_final_enabled(*on);
            cx.notify();
        }));
        let mut rows = vec![
            setting_row("Smart routing", "A thread's first message goes to the cheapest free account when the task is small. A large task is planned by the strong account and built by the cheap one. A thread can override this from the + menu. Off by default.", routing_switch, cx),
            setting_row("Strong account", "Writes the plan of a large task (a step plan only, no file edits).", self.render_strong_picker(cx), cx),
            setting_row("Strong account reviews the result", "After the build, the strong account reads the diff once in its own thread and replies with a short verdict.", review_switch, cx),
        ];
        let order = agent::routing_prefs::cost_order();
        let count = order.len();
        for (position, provider) in order.iter().enumerate() {
            let description = if position == 0 { "Cheapest: tried first." } else { "" };
            rows.push(setting_row(provider_label(provider), description, self.render_cost_order_row(position, count, provider, cx), cx));
        }
        v_flex().child(settings_section("Smart routing", "Small tasks go cheap. Large tasks are planned strong, built cheap. Accounts at their limit are skipped. Order of providers, cheapest first:", settings_card(rows, cx), cx))
    }
}
