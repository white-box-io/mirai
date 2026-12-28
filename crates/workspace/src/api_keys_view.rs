//! Settings → API keys: model keys (NVIDIA, DigitalOcean, Cloudflare, …) that every OpenCode account can use.
//! The page lists saved keys with their account, test result and (Cloudflare) today's free neurons left.
//! "Add key" opens a sheet: pick a service, say whose account it is, paste one or many keys.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::sheet::Sheet;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Sizable as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde_json::Value;
use std::collections::HashMap;

use crate::settings_kit::CONTROL_HEIGHT;
use crate::settings_view::mirai_tool;

use crate::{MiraiWindow, settings_kit};

pub(crate) const CUSTOM: &str = "custom";
const SHEET_WIDTH: Pixels = px(520.);

/// One service the sheet offers: id, name, one line on what is free, where to get a key.
pub(crate) struct ServiceChoice {
    pub(crate) id: &'static str,
    pub(crate) name: &'static str,
    pub(crate) note: &'static str,
    pub(crate) key_page: Option<&'static str>,
}

pub(crate) const CHOICES: [ServiceChoice; 5] = [
    ServiceChoice { id: "nvidia", name: "NVIDIA", note: "Free with rate limits", key_page: Some("https://build.nvidia.com/settings/api-keys") },
    ServiceChoice { id: "cloudflare", name: "Cloudflare", note: "10,000 neurons free a day", key_page: Some("https://dash.cloudflare.com/profile/api-tokens") },
    ServiceChoice { id: "or-free", name: "OpenRouter", note: "Free models only, 50 a day", key_page: Some("https://openrouter.ai/settings/keys") },
    ServiceChoice { id: "do", name: "DigitalOcean", note: "Paid credit, needs a card", key_page: Some("https://cloud.digitalocean.com/model-studio/manage-keys") },
    ServiceChoice { id: CUSTOM, name: "Custom", note: "Any OpenAI-style API", key_page: None },
];

/// Cloudflare usage for one key: neurons used today, or why it could not be read.
#[derive(Clone)]
pub(crate) enum Usage {
    Loading,
    Read { used: f64, limit: f64, unit: String, resets_in_minutes: i64, read_at: u64 },
    /// The refresh failed; `last_good` is the reading from before, if there was one.
    Failed { reason: String, last_good: Option<Box<Usage>> },
}

pub(crate) struct ApiKeysPage {
    keys_input: Entity<InputState>,
    name_input: Entity<InputState>,
    url_input: Entity<InputState>,
    account_input: Entity<InputState>,
    email_input: Entity<InputState>,
    pub(crate) service: &'static str,
    /// Saved keys from `api_keys_list`; None until loaded.
    pub(crate) rows: Option<Vec<Value>>,
    /// Test result per provider id.
    pub(crate) tests: HashMap<String, (settings_kit::Tone, String)>,
    pub(crate) usage: HashMap<String, Usage>,
    /// "Mirai agent" switch per service base id (nvidia, not nvidia-2).
    pub(crate) mirai_agent_on: HashMap<String, bool>,
    adding: bool,
    pub(crate) search_input: Entity<InputState>,
    /// The service picked in the list's menu; None shows all.
    pub(crate) service_filter: Option<&'static str>,
    /// What the last "Check and save" said, shown in the sheet: (worked, line) per key.
    add_results: Vec<(bool, String)>,
}

impl ApiKeysPage {
    pub fn new(window: &mut Window, cx: &mut App) -> Self {
        Self {
            keys_input: cx.new(|cx| InputState::new(window, cx).placeholder("Paste one or more keys, separated by spaces").masked(true)),
            name_input: cx.new(|cx| InputState::new(window, cx).placeholder("e.g. groq")),
            url_input: cx.new(|cx| InputState::new(window, cx).placeholder("https://…/v1")),
            account_input: cx.new(|cx| InputState::new(window, cx).placeholder("32-character account ID")),
            email_input: cx.new(|cx| InputState::new(window, cx).placeholder("you@gmail.com")),
            service: "nvidia",
            rows: None,
            tests: HashMap::new(),
            usage: HashMap::new(),
            mirai_agent_on: HashMap::new(),
            adding: false,
            search_input: cx.new(|cx| InputState::new(window, cx).placeholder("Search account or key")),
            service_filter: None,
            add_results: Vec::new(),
        }
    }

    /// Read the saved keys again on the next draw.
    pub fn reload(&mut self) {
        self.rows = None;
    }
}

pub(crate) fn text(row: &Value, key: &str) -> String {
    row.get(key).and_then(Value::as_str).unwrap_or_default().to_string()
}

/// The service behind a saved key, from its address, for its logo.
pub(crate) fn service_of(row: &Value) -> &'static str {
    let base_url = text(row, "baseUrl");
    if base_url.contains("nvidia.com") {
        "nvidia"
    } else if base_url.contains("cloudflare.com") {
        "cloudflare"
    } else if base_url.contains("openrouter.ai") {
        "or-free"
    } else if base_url.contains("digitalocean") || base_url.contains("do-ai.run") {
        "do"
    } else {
        CUSTOM
    }
}

/// Cloudflare and OpenRouter tell how much of today's free use is left.
pub(crate) fn has_daily_usage(row: &Value) -> bool {
    let base_url = text(row, "baseUrl");
    base_url.contains("api.cloudflare.com") || base_url.contains("openrouter.ai")
}

/// 9524 → "9,524".
pub(crate) fn thousands(value: f64) -> String {
    let digits = (value.max(0.0).round() as u64).to_string();
    let mut grouped = String::new();
    for (position, digit) in digits.chars().enumerate() {
        if position > 0 && (digits.len() - position) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    grouped
}

/// 130 → "2h 10m", 45 → "45m".
pub(crate) fn hours_and_minutes(minutes: i64) -> String {
    if minutes >= 60 { format!("{}h {}m", minutes / 60, minutes % 60) } else { format!("{minutes}m") }
}

impl MiraiWindow {
    pub(crate) fn open_add_key_sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.api_keys.add_results.clear();
        let view = cx.entity();
        window.open_sheet(cx, move |sheet, _, cx| fill_add_key_sheet(sheet, &view, cx));
    }

    pub(crate) fn load_api_keys(&mut self, cx: &mut Context<Self>) {
        let hub = self.hub.clone();
        cx.spawn(async move |this, cx| {
            let answer = mirai_tool(&hub, "api_keys_list", serde_json::json!({})).await;
            let loaded = answer.get("keys").and_then(Value::as_array).cloned();
            let _ = this.update(cx, |this, cx| {
                let Some(rows) = loaded else {
                    this.api_keys.rows.get_or_insert_with(Vec::new);
                    cx.notify();
                    return;
                };
                for row in rows.iter().filter(|row| has_daily_usage(row)) {
                    this.load_usage(text(row, "providerId"), cx);
                }
                this.api_keys.rows = Some(rows);
                this.read_mirai_agent_flags();
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn load_usage(&mut self, provider_id: String, cx: &mut Context<Self>) {
        if crate::api_keys_usage::last_good(self.api_keys.usage.get(&provider_id)).is_none() {
            self.api_keys.usage.insert(provider_id.clone(), Usage::Loading);
        }
        let hub = self.hub.clone();
        cx.spawn(async move |this, cx| {
            let answer = mirai_tool(&hub, "api_keys_usage", serde_json::json!({ "provider_id": provider_id })).await;
            let _ = this.update(cx, |this, cx| {
                let usage = crate::api_keys_usage::usage_after_answer(this.api_keys.usage.get(&provider_id), &answer, agent::quota::now_seconds());
                this.api_keys.usage.insert(provider_id, usage);
                cx.notify();
            });
        })
        .detach();
    }

    fn add_api_keys(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let keys = self.api_keys.keys_input.read(cx).value().to_string();
        if keys.trim().is_empty() || self.api_keys.adding {
            return;
        }
        let (service, base_url) = if self.api_keys.service == CUSTOM {
            (self.api_keys.name_input.read(cx).value().to_string(), self.api_keys.url_input.read(cx).value().to_string())
        } else {
            (self.api_keys.service.to_string(), String::new())
        };
        let account_id = self.api_keys.account_input.read(cx).value().to_string();
        let account = self.api_keys.email_input.read(cx).value().to_string();
        self.api_keys.keys_input.update(cx, |input, cx| input.set_value("", window, cx));
        self.api_keys.adding = true;
        self.api_keys.add_results.clear();
        cx.notify();
        let hub = self.hub.clone();
        let retry_keys = keys.clone();
        cx.spawn_in(window, async move |this, cx| {
            let answer = mirai_tool(&hub, "api_keys_add", serde_json::json!({ "service": service, "base_url": base_url, "account_id": account_id, "account": account, "keys": keys })).await;
            let results = add_results(&answer);
            let all_saved = !results.is_empty() && results.iter().all(|(saved, _)| *saved);
            let _ = this.update_in(cx, |this, window, cx| {
                this.api_keys.adding = false;
                let none_saved = results.iter().all(|(saved, _)| !*saved);
                this.api_keys.add_results = results;
                if none_saved {
                    this.api_keys.keys_input.update(cx, |input, cx| input.set_value(retry_keys.clone(), window, cx));
                }
                this.load_api_keys(cx);
                if all_saved {
                    hub.read().notice.replace(add_summary(&this.api_keys.add_results));
                    window.close_sheet(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn test_api_key(&mut self, provider_id: String, cx: &mut Context<Self>) {
        self.api_keys.tests.insert(provider_id.clone(), (settings_kit::Tone::Busy, "testing…".into()));
        cx.notify();
        let hub = self.hub.clone();
        cx.spawn(async move |this, cx| {
            let answer = mirai_tool(&hub, "api_keys_test", serde_json::json!({ "provider_id": provider_id })).await;
            let result = if answer.get("ok").and_then(Value::as_bool) == Some(true) {
                let seconds = answer.get("seconds").and_then(Value::as_f64).unwrap_or_default();
                (if seconds > 15.0 { settings_kit::Tone::Warn } else { settings_kit::Tone::Good }, format!("working · {seconds} s"))
            } else {
                (settings_kit::Tone::Bad, text(&answer, "error"))
            };
            let _ = this.update(cx, |this, cx| {
                let counted = this.api_keys.rows.as_ref().is_some_and(|rows| rows.iter().any(|row| text(row, "providerId") == provider_id && has_daily_usage(row)));
                if counted {
                    this.load_usage(provider_id.clone(), cx);
                }
                this.api_keys.tests.insert(provider_id, result);
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn remove_api_key(&mut self, provider_id: String, cx: &mut Context<Self>) {
        let hub = self.hub.clone();
        cx.spawn(async move |this, cx| {
            let answer = mirai_tool(&hub, "api_keys_remove", serde_json::json!({ "provider_id": provider_id })).await;
            let notice = match answer.get("error").and_then(Value::as_str) {
                Some(error) => format!("API keys: {error}"),
                None => format!("removed {provider_id}"),
            };
            hub.read().notice.replace(notice);
            let _ = this.update(cx, |this, cx| {
                this.api_keys.tests.remove(&provider_id);
                this.api_keys.usage.remove(&provider_id);
                this.load_api_keys(cx);
            });
        })
        .detach();
    }
}

/// One tile per service: name and what is free, the picked one outlined in the accent.
fn service_tile(choice: &'static ServiceChoice, selected: bool, view: &Entity<MiraiWindow>, cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    let palette = ::theme::palette(cx);
    let view = view.clone();
    v_flex()
        .id(SharedString::from(format!("api-service-{}", choice.id)))
        .flex_1()
        .min_w_0()
        .px_3()
        .py_2p5()
        .rounded(ui::kit::tokens::radius_md())
        .border_1()
        .cursor_pointer()
        .when(selected, |tile| tile.border_color(palette.line_strong).bg(palette.active))
        .when(!selected, |tile| tile.border_color(palette.line).hover(move |style| style.bg(palette.hover)))
        .gap_1p5()
        .child(h_flex().gap_2().items_center().child(if choice.id == CUSTOM { ui::mirai_icon("key").small().text_color(theme.muted_foreground).into_any_element() } else { ui::brand_icon(choice.id, px(16.), theme) }).child(div().text_size(ui::kit::tokens::text_ui(cx)).font_weight(FontWeight::MEDIUM).child(choice.name)))
        .child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.muted_foreground).truncate().child(choice.note))
        .on_click(move |_, _, cx| {
            view.update(cx, |this, cx| {
                this.api_keys.service = choice.id;
                cx.notify();
            })
        })
}

fn labelled(label: &str, hint: &str, control: impl IntoElement, cx: &App) -> Div {
    let theme = cx.theme();
    v_flex()
        .gap_1p5()
        .child(h_flex().gap_2().items_baseline().child(div().text_size(ui::kit::tokens::text_ui(cx)).font_weight(FontWeight::MEDIUM).child(label.to_string())).when(!hint.is_empty(), |row| row.child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.muted_foreground).child(hint.to_string()))))
        .child(control)
}

fn fill_add_key_sheet(sheet: Sheet, view: &Entity<MiraiWindow>, cx: &App) -> Sheet {
    let theme = cx.theme();
    let page = &view.read(cx).api_keys;
    let service = page.service;
    let choice = CHOICES.iter().find(|choice| choice.id == service).unwrap_or(&CHOICES[0]);
    let tiles = |range: std::ops::Range<usize>| {
        let mut row = h_flex().gap_2();
        for choice in &CHOICES[range] {
            row = row.child(service_tile(choice, choice.id == service, view, cx));
        }
        row
    };
    let key_link = choice.key_page.map(|url| {
        Button::new("api-key-get").ghost().h(CONTROL_HEIGHT).icon(ui::mirai_icon("external-link")).label(format!("Get a {} key", choice.name)).on_click(move |_, _, cx| cx.open_url(url))
    });
    let cloudflare_note = (service == "cloudflare").then(|| {
        div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.muted_foreground).child("Give the token Workers AI: Read and Account Analytics: Read, so Mirai can show neurons left.")
    });
    let results = (!page.add_results.is_empty()).then(|| {
        let mut box_ = v_flex().gap_1().px_3().py_2().rounded(theme.radius).bg(theme.secondary);
        for (saved, line) in &page.add_results {
            let color = if *saved { theme.muted_foreground } else { theme.danger };
            box_ = box_.child(h_flex().gap_2().items_center().text_size(ui::kit::tokens::text_ui(cx)).child((if *saved { ui::mirai_icon("check") } else { ui::mirai_icon("x-circle") }).xsmall().text_color(color)).child(div().min_w_0().truncate().child(line.clone())));
        }
        box_
    });
    let body = v_flex()
        .gap_5()
        .pb_4()
        .child(labelled("Service", "", v_flex().gap_2().child(tiles(0..3)).child(tiles(3..5)), cx))
        .when(service == CUSTOM, |body| {
            body.child(labelled("Name", "short, lower case", Input::new(&page.name_input).h(CONTROL_HEIGHT), cx)).child(labelled("Base URL", "OpenAI-style, ends in /v1", Input::new(&page.url_input).h(CONTROL_HEIGHT), cx))
        })
        .when(service == "cloudflare", |body| body.child(labelled("Account ID", "Dashboard → Workers AI", Input::new(&page.account_input).h(CONTROL_HEIGHT), cx)))
        .child(labelled("Account", "the email you signed up with, so you can tell keys apart", Input::new(&page.email_input).h(CONTROL_HEIGHT), cx))
        .child(labelled("Keys", "one or many; each is checked with a one-token chat", Input::new(&page.keys_input).h(CONTROL_HEIGHT), cx))
        .child(h_flex().gap_2().items_center().children(key_link).child(div().flex_1()))
        .children(cloudflare_note)
        .children(results);
    let adding = page.adding;
    let save_view = view.clone();
    let footer = h_flex()
        .w_full()
        .gap_2()
        .child(div().flex_1())
        .child(Button::new("api-key-cancel").outline().h(CONTROL_HEIGHT).label("Cancel").on_click(|_, window, cx| window.close_sheet(cx)))
        .child(Button::new("api-key-save").primary().h(CONTROL_HEIGHT).label(if adding { "Checking…" } else { "Check and save" }).disabled(adding).on_click(move |_, window, cx| save_view.update(cx, |this, cx| this.add_api_keys(window, cx))));
    sheet.title("Add API key").size(SHEET_WIDTH).child(body).footer(footer)
}

/// (saved, line) per key from `api_keys_add`.
fn add_results(answer: &Value) -> Vec<(bool, String)> {
    if let Some(error) = answer.get("error").and_then(Value::as_str) {
        return vec![(false, crate::api_keys_usage::fetch_error_line(error))];
    }
    answer
        .get("results")
        .and_then(Value::as_array)
        .map(|results| {
            results
                .iter()
                .map(|result| match result.get("error").and_then(Value::as_str) {
                    Some(error) => (false, format!("{}: {}", text(result, "key"), crate::api_keys_usage::fetch_error_line(error))),
                    None => (true, format!("Saved {} · {} models", text(result, "providerId"), result.get("models").and_then(Value::as_u64).unwrap_or(0))),
                })
                .collect()
        })
        .unwrap_or_default()
}

fn add_summary(results: &[(bool, String)]) -> String {
    results.iter().map(|(_, line)| line.as_str()).collect::<Vec<_>>().join("; ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn numbers_read_well() {
        assert_eq!(thousands(9524.4), "9,524");
        assert_eq!(thousands(10000.0), "10,000");
        assert_eq!(thousands(475.0), "475");
        assert_eq!(hours_and_minutes(130), "2h 10m");
        assert_eq!(hours_and_minutes(45), "45m");
    }
}
