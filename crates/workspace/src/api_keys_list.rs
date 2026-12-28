//! Settings → API keys list, in the Accounts look: two-tone headline with Test all and Add key,
//! four figure cards, search and a service menu, then one section per service with a card per key.
//! Services without a key get a dashed card that opens the add sheet on that service.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde_json::Value;

use ui::kit::accounts::{card, card_radius, count_word, figure_card, meter_color, mono, spread_row, thin_meter};
use ui::kit::settings::settings_page_header;
use crate::settings_kit::{CONTROL_HEIGHT, empty_list};
use crate::api_keys_usage::{failure_line, stale_line};
use crate::api_keys_view::{CHOICES, CUSTOM, ServiceChoice, Usage, has_daily_usage, hours_and_minutes, service_of, text, thousands};
use crate::{MiraiWindow, settings_kit};

const CARD_WIDTH: f32 = 340.;

fn choice(service: &str) -> &'static ServiceChoice {
    CHOICES.iter().find(|choice| choice.id == service).unwrap_or(&CHOICES[CHOICES.len() - 1])
}

fn model_count(row: &Value) -> u64 {
    row.get("models").and_then(Value::as_u64).unwrap_or(0)
}

fn matches_search(row: &Value, query: &str) -> bool {
    query.is_empty() || ["title", "account", "key", "providerId"].iter().any(|field| text(row, field).to_lowercase().contains(query))
}

fn is_used_up(usage: Option<&Usage>) -> bool {
    matches!(usage, Some(Usage::Read { used, limit, .. }) if used >= limit)
}

fn usage_meter(usage: &Usage, cx: &App) -> Div {
    let theme = cx.theme();
    let Usage::Read { used, limit, unit, .. } = usage else { return v_flex() };
    let percent = if *limit > 0.0 { used / limit * 100.0 } else { 0.0 };
    let color = if percent >= 100.0 { theme.warning } else { meter_color(percent, cx) };
    v_flex()
        .w_full()
        .gap(px(6.))
        .child(spread_row().child(mono(format!("{unit} today"), theme.muted_foreground, cx)).child(div().flex_1()).child(mono(format!("{} of {}", thousands(*used), thousands(*limit)), theme.foreground, cx)))
        .child(thin_meter((percent / 100.0) as f32, color, cx))
}

fn service_logo(service: &str, size: Pixels, cx: &App) -> AnyElement {
    if service == CUSTOM {
        return ui::mirai_icon("key").size(size).text_color(cx.theme().muted_foreground).into_any_element();
    }
    ui::brand_icon(service, size, cx.theme())
}

/// Logo, service name and a muted line about its keys.
fn service_heading(service: &str, name: &'static str, summary: String, cx: &App) -> Div {
    h_flex()
        .min_w_0()
        .gap_2()
        .items_center()
        .child(service_logo(service, px(18.), cx))
        .child(div().text_size(ui::kit::tokens::text_ui(cx)).font_weight(FontWeight::MEDIUM).child(name))
        .child(div().min_w_0().truncate().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(cx.theme().muted_foreground).child(summary))
}

impl MiraiWindow {
    pub(crate) fn render_api_keys(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        if self.api_keys.rows.is_none() {
            self.api_keys.rows = Some(Vec::new());
            self.load_api_keys(cx);
        }
        let rows = self.api_keys.rows.clone().unwrap_or_default();
        let query = self.api_keys.search_input.read(cx).value().trim().to_lowercase();
        let filter = self.api_keys.service_filter;

        let mut sections = v_flex().w_full().gap(px(44.));
        let mut any_shown = false;
        for service in CHOICES.iter().map(|choice| choice.id).filter(|service| filter.is_none_or(|chosen| chosen == *service)) {
            let in_service: Vec<&Value> = rows.iter().filter(|row| service_of(row) == service).collect();
            let shown: Vec<&Value> = in_service.iter().copied().filter(|row| matches_search(row, &query)).collect();
            if in_service.is_empty() {
                if service != CUSTOM && query.is_empty() {
                    sections = sections.child(self.render_empty_service(service, cx));
                    any_shown = true;
                }
                continue;
            }
            if !shown.is_empty() {
                sections = sections.child(self.render_service_section(service, &shown, in_service.len(), cx));
                any_shown = true;
            }
        }
        if !any_shown {
            let show_all = Button::new("api-keys-show-all").outline().h(CONTROL_HEIGHT).label("Show all").on_click(cx.listener(|this, _, window, cx| {
                this.api_keys.service_filter = None;
                this.api_keys.search_input.update(cx, |input, cx| input.set_value("", window, cx));
                cx.notify();
            }));
            sections = sections.child(empty_list("key", "No key matches.", Some(show_all.into_any_element()), cx));
        }
        v_flex()
            .w_full()
            .gap(px(24.))
            .child(self.render_api_keys_header(&rows, cx))
            .child(self.render_api_key_figures(&rows, cx))
            .child(self.render_api_keys_filter(&rows, cx))
            .child(sections)
    }

    fn render_api_keys_header(&self, rows: &[Value], cx: &mut Context<Self>) -> Div {
        let provider_ids: Vec<String> = rows.iter().map(|row| text(row, "providerId")).collect();
        let actions = h_flex()
            .gap_1()
            .flex_wrap()
            .items_center()
            .when(!provider_ids.is_empty(), |actions| {
                actions.child(Button::new("api-keys-test-all").ghost().h(CONTROL_HEIGHT).label("Test all").on_click(cx.listener(move |this, _, _, cx| {
                    for provider_id in &provider_ids {
                        this.test_api_key(provider_id.clone(), cx);
                    }
                })))
            })
            .child(Button::new("api-keys-add").primary().h(CONTROL_HEIGHT).icon(ui::mirai_icon("plus")).label("Add key").on_click(cx.listener(|this, _, window, cx| this.open_add_key_sheet(window, cx))));
        settings_page_header("API keys", "", actions, cx)
    }

    fn render_api_key_figures(&self, rows: &[Value], cx: &App) -> Div {
        let services = CHOICES.iter().filter(|choice| rows.iter().any(|row| service_of(row) == choice.id)).count();
        let models: u64 = rows.iter().map(model_count).sum();
        let working = rows.iter().filter(|row| matches!(self.api_keys.tests.get(&text(row, "providerId")), Some((settings_kit::Tone::Good | settings_kit::Tone::Warn, _)))).count();
        let limited: Vec<&Value> = rows.iter().filter(|row| is_used_up(self.api_keys.usage.get(&text(row, "providerId")))).collect();
        let limited_hint = match limited.as_slice() {
            [] => "none used up today".to_string(),
            [only] => match self.api_keys.usage.get(&text(only, "providerId")) {
                Some(Usage::Read { resets_in_minutes, .. }) if *resets_in_minutes > 0 => format!("{} · back in {}", text(only, "title"), hours_and_minutes(*resets_in_minutes)),
                _ => text(only, "title"),
            },
            _ => "back after the daily reset".to_string(),
        };
        let services_hint = if services == 1 { "one service".to_string() } else { format!("across {services} services") };
        h_flex()
            .w_full()
            .flex_wrap()
            .items_stretch()
            .gap_3()
            .child(figure_card(rows.len().to_string(), "keys", None, services_hint, cx))
            .child(figure_card(models.to_string(), "models", None, "ready in any OpenCode thread".into(), cx))
            .child(figure_card(working.to_string(), "working", None, "passed the last test".into(), cx))
            .child(figure_card(limited.len().to_string(), "at a limit", None, limited_hint, cx))
    }

    fn render_api_keys_filter(&self, rows: &[Value], cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let label = self.api_keys.service_filter.map(|service| choice(service).name).unwrap_or("All services");
        let choices: Vec<(Option<&'static str>, String)> = std::iter::once((None, format!("All services  ·  {}", rows.len())))
            .chain(CHOICES.iter().map(|choice| (Some(choice.id), format!("{}  ·  {}", choice.name, rows.iter().filter(|row| service_of(row) == choice.id).count()))))
            .collect();
        let view = cx.entity();
        let menu = Button::new("api-keys-service-filter").outline().h(CONTROL_HEIGHT).label(label).dropdown_caret(true).dropdown_menu(move |menu, _, _| {
            let mut menu = ui::picker_menu(menu);
            for (service, line) in choices.clone() {
                let view = view.clone();
                menu = menu.item(PopupMenuItem::new(line).on_click(move |_, _, cx| {
                    view.update(cx, |this, cx| {
                        this.api_keys.service_filter = service;
                        cx.notify();
                    })
                }));
            }
            menu
        });
        let search = Input::new(&self.api_keys.search_input).h(CONTROL_HEIGHT).cleanable(true).prefix(ui::mirai_icon("search").small().text_color(theme.muted_foreground));
        spread_row().child(div().w(px(260.)).max_w_full().child(search)).child(menu)
    }

    fn render_service_section(&self, service: &'static str, rows: &[&Value], all_in_service: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let service_choice = choice(service);
        let summary = if rows.len() == all_in_service {
            let keys = if all_in_service == 1 { "One key".to_string() } else { format!("{} keys", count_word(all_in_service)) };
            format!("{keys}, {}.", service_choice.note.to_lowercase())
        } else {
            format!("{} found.", count_word(rows.len()))
        };
        let models: u64 = rows.iter().map(|row| model_count(row)).sum();
        let link = service_choice.key_page.map(|url| {
            Button::new(SharedString::from(format!("api-get-key-{service}"))).ghost().h(CONTROL_HEIGHT).icon(ui::mirai_icon("external-link")).label("Get a key").on_click(move |_, _, cx| cx.open_url(url))
        });
        let heading = spread_row()
            .flex_wrap()
            .items_end()
            .child(service_heading(service, service_choice.name, summary, cx))
            .child(div().flex_1())
            .child(h_flex().gap_2().items_center().child(mono(format!("{models} models"), theme.muted_foreground, cx)).children(link));
        let cards: Vec<AnyElement> = rows.iter().map(|row| self.render_key_card(row, cx)).collect();
        v_flex().w_full().gap(px(18.)).child(heading).child(ui::kit::accounts::card_grid(cards))
    }

    fn key_state(&self, provider_id: &str, cx: &App) -> (String, Hsla) {
        let theme = cx.theme();
        if is_used_up(self.api_keys.usage.get(provider_id)) {
            return ("at limit".into(), theme.warning);
        }
        match self.api_keys.tests.get(provider_id) {
            Some((settings_kit::Tone::Good, label)) => (label.clone(), theme.muted_foreground),
            Some((settings_kit::Tone::Warn, label)) => (label.clone(), theme.warning),
            Some((settings_kit::Tone::Bad, label)) => (label.lines().next().unwrap_or("failed").to_string(), theme.danger),
            Some((settings_kit::Tone::Busy, label)) => (label.clone(), theme.muted_foreground),
            None => ("untested".into(), theme.muted_foreground),
        }
    }

    fn render_key_card(&self, row: &Value, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let provider_id = text(row, "providerId");
        let title = Some(text(row, "title")).filter(|title| !title.is_empty()).unwrap_or_else(|| provider_id.clone());
        let (state, state_color) = self.key_state(&provider_id, cx);
        let top = spread_row()
            .items_start()
            .child(v_flex().flex_1().min_w_0().gap(px(3.)).child(div().truncate().text_size(ui::kit::scale::TypeStyle::Title.size(cx)).font_weight(FontWeight::MEDIUM).child(title)).when(!text(row, "account").is_empty(), |column| column.child(mono(text(row, "account"), theme.muted_foreground, cx).truncate())))
            .child(div().max_w(px(150.)).child(mono(state, state_color, cx).truncate()));
        let key_line = spread_row().child(mono("key", theme.muted_foreground.opacity(0.7), cx)).child(div().flex_1()).child(mono(text(row, "key"), theme.foreground, cx));
        let usage = has_daily_usage(row).then(|| self.render_key_usage(&provider_id, self.api_keys.usage.get(&provider_id), cx));
        let testing = matches!(self.api_keys.tests.get(&provider_id), Some((settings_kit::Tone::Busy, _)));
        let (test_id, remove_id) = (provider_id.clone(), provider_id.clone());
        let mirai_agent_on = self.is_mirai_agent_on(&provider_id);
        let agent_id = provider_id.clone();
        let agent_switch = Switch::new(SharedString::from(format!("api-key-mirai-agent-{provider_id}"))).checked(mirai_agent_on).on_click(cx.listener(move |this, _, _, cx| {
            agent::sounds::play(agent::sounds::Sound::Toggle);
            this.set_mirai_agent_for(&agent_id, !mirai_agent_on);
            cx.notify();
        }));
        let agent_row = h_flex().gap(px(7.)).items_center().child(agent_switch).child(div().text_size(ui::synara::ui_sm_size(cx)).text_color(theme.muted_foreground).child("Mirai agent"));
        let footer = spread_row()
            .child(mono(format!("{} models", model_count(row)), theme.muted_foreground, cx))
            .child(div().flex_1())
            .child(Button::new(SharedString::from(format!("api-key-test-{provider_id}"))).outline().h(CONTROL_HEIGHT).label("Test").loading(testing).on_click(cx.listener(move |this, _, _, cx| this.test_api_key(test_id.clone(), cx))))
            .child(
                Button::new(SharedString::from(format!("api-key-remove-{provider_id}")))
                    .ghost()
                    .with_size(CONTROL_HEIGHT)
                    .icon(ui::mirai_icon("trash"))
                    .tooltip("Remove this key")
                    .on_click(cx.listener(move |this, _, _, cx| this.remove_api_key(remove_id.clone(), cx))),
            );
        card(cx).w(px(CARD_WIDTH)).flex_grow(1.).min_w_0().px(px(22.)).py(px(18.)).gap(px(14.)).child(top).child(key_line).children(usage).child(div().flex_1()).child(agent_row).child(footer).into_any_element()
    }

    fn render_key_usage(&self, provider_id: &str, usage: Option<&Usage>, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme().clone();
        match usage {
            Some(read @ Usage::Read { .. }) => usage_meter(read, cx),
            Some(Usage::Failed { reason, last_good }) => {
                let retry_id = provider_id.to_string();
                let retry = Button::new(SharedString::from(format!("api-key-usage-retry-{provider_id}"))).ghost().h(CONTROL_HEIGHT).label("Retry").on_click(cx.listener(move |this, _, _, cx| this.load_usage(retry_id.clone(), cx)));
                let note = match last_good.as_deref() {
                    Some(Usage::Read { read_at, .. }) => stale_line(*read_at, agent::quota::now_seconds()),
                    _ => failure_line(reason),
                };
                let mut column = v_flex().w_full().gap(px(6.));
                if let Some(good) = last_good.as_deref() {
                    column = column.child(usage_meter(good, cx));
                }
                column.child(spread_row().child(div().flex_1().min_w_0().child(mono(note, theme.muted_foreground, cx).truncate())).child(retry))
            }
            _ => v_flex().child(mono("reading today's use…", theme.muted_foreground, cx)),
        }
    }

    fn render_empty_service(&self, service: &'static str, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let service_choice = choice(service);
        let add = Button::new(SharedString::from(format!("api-add-{service}"))).outline().h(CONTROL_HEIGHT).label(format!("Add {} key", service_choice.name)).on_click(cx.listener(move |this, _, window, cx| {
            this.api_keys.service = service;
            this.open_add_key_sheet(window, cx);
        }));
        let dashed = h_flex()
            .w_full()
            .flex_wrap()
            .items_center()
            .gap_3()
            .px(px(22.))
            .py(px(18.))
            .rounded(card_radius())
            .border_1()
            .border_dashed()
            .border_color(::theme::palette(cx).line_strong)
            .child(div().flex_1().min_w(px(240.)).text_size(ui::synara::ui_sm_size(cx)).text_color(theme.muted_foreground).child(format!("{}. Add a key to use its models in OpenCode.", service_choice.note)))
            .child(add);
        v_flex().w_full().gap(px(18.)).child(service_heading(service, service_choice.name, "No key yet.".to_string(), cx)).child(dashed)
    }
}
