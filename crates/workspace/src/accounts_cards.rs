//! One provider's section in Settings → Accounts: logo, two-tone title, 30-day numbers, then a
//! wrapping grid of account cards (name, email, state, quota bar, On and Keep warm switches).

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use hub::HubCall;
use serde_json::Value;

use crate::MiraiWindow;
use crate::accounts_list::is_free;
use ui::kit::accounts::{card, count_word, meter_color, mono, spread_row, thin_meter};
use crate::accounts_view::{AccountRow, account_accent, provider_label};
use crate::settings_kit::CONTROL_HEIGHT;

const CARD_MIN_WIDTH: f32 = 340.;
/// Cards shown per provider before "Show all"; dozens of cards with switches slow every frame.
const CARDS_BEFORE_SHOW_ALL: usize = 6;

/// Last-30-days numbers for one provider, from the scorecard.
pub(crate) fn provider_stats(scorecard: &[Value], provider: &str) -> Option<(f64, f64, f64)> {
    let row = scorecard.iter().find(|row| row.get("name").and_then(Value::as_str) == Some(provider))?;
    let number = |key: &str| row.get(key).and_then(Value::as_f64).unwrap_or(0.0);
    (number("tasks") > 0.0).then(|| (number("tasks"), number("successRate"), number("averageSeconds")))
}

/// "running", "sleeping", "at limit", "signed out".
fn state_word(row: &AccountRow) -> &'static str {
    if row.is_not_installed() {
        return "not installed";
    }
    if row.hidden {
        return "off";
    }
    if row.limited {
        return "at limit";
    }
    match row.state.as_str() {
        "ready" => "ready",
        "busy" => "working",
        "starting" => "starting",
        "frozen" => "sleeping",
        "down" if row.needs_sign_in() => "signed out",
        "down" => "down",
        _ => "sleeping",
    }
}

fn state_color(row: &AccountRow, cx: &App) -> Hsla {
    let theme = cx.theme();
    match state_word(row) {
        "at limit" => theme.warning,
        "signed out" | "down" => theme.danger,
        _ => theme.muted_foreground,
    }
}

impl MiraiWindow {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn render_provider_section(&self, provider: &str, accounts: &[&AccountRow], all_in_provider: usize, scorecard: &[Value], keep_warm: &[String], accents: &std::collections::BTreeMap<String, String>, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let free = accounts.iter().filter(|row| is_free(row)).count();
        let mut ordered: Vec<&AccountRow> = accounts.to_vec();
        ordered.sort_by_key(|row| row.hidden);
        let expanded = self.accounts_ui.expanded_providers.contains(provider);
        let shown = if expanded { ordered.len() } else { ordered.len().min(CARDS_BEFORE_SHOW_ALL) };
        let cards: Vec<AnyElement> = ordered.iter().take(shown).map(|row| self.render_account_card(row, keep_warm.contains(&row.id), account_accent(accents, &row.id), cx)).collect();
        let toggle = (ordered.len() > CARDS_BEFORE_SHOW_ALL).then(|| self.render_show_all_button(provider, expanded, ordered.len(), cx));
        let summary = if accounts.len() == all_in_provider { format!("{} of {} free.", count_word(free), count_word(all_in_provider).to_lowercase()) } else { format!("{} found.", count_word(accounts.len())) };
        let stats = provider_stats(scorecard, provider).map(|(tasks, success, seconds)| format!("{tasks:.0} tasks · 30 days · {success:.0}% done · {seconds:.0} s a turn"));
        let heading = spread_row()
            .flex_wrap()
            .items_end()
            .child(
                h_flex()
                    .min_w_0()
                    .gap_2()
                    .items_center()
                    .child(ui::brand_icon(provider, px(18.), &theme))
                    .child(div().text_size(ui::kit::tokens::text_ui(cx)).font_weight(FontWeight::MEDIUM).truncate().child(provider_label(provider).to_string()))
                    .child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.muted_foreground).child(summary)),
            )
            .child(div().flex_1())
            .children(stats.map(|line| mono(line, theme.muted_foreground, cx)));
        v_flex().w_full().gap(px(18.)).child(heading).child(ui::kit::accounts::card_grid(cards)).children(toggle.map(|button| h_flex().child(button)))
    }

    fn render_show_all_button(&self, provider: &str, expanded: bool, total: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let provider = provider.to_string();
        let label = if expanded { "Show fewer".to_string() } else { format!("Show all {total}") };
        Button::new(SharedString::from(format!("account-show-all-{provider}"))).ghost().h(CONTROL_HEIGHT).icon(ui::mirai_icon(if expanded { "chevron-up" } else { "chevron-down" })).label(label).on_click(cx.listener(move |this, _, _, cx| {
            if !this.accounts_ui.expanded_providers.remove(&provider) {
                this.accounts_ui.expanded_providers.insert(provider.clone());
            }
            cx.notify();
        }))
    }

    fn render_account_card(&self, row: &AccountRow, keeps_warm: bool, accent: Option<Hsla>, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let (title, identity) = row.title_and_identity();
        let open_id = row.id.clone();
        let top = spread_row()
            .items_start()
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(3.))
                    .child(div().truncate().text_size(ui::kit::scale::TypeStyle::Title.size(cx)).font_weight(FontWeight::MEDIUM).when_some(accent, |name, color| name.text_color(color)).child(title))
                    .when(!identity.is_empty(), |column| column.child(mono(identity, theme.muted_foreground, cx).truncate())),
            )
            .when(row.is_default, |line| line.child(mono("default", theme.muted_foreground, cx)))
            .child(mono(state_word(row), state_color(row, cx), cx));
        let age_label = row.quota_age_label();
        let quota = row.quota_meters().into_iter().next().map(|meter| {
            let used = (100.0 - meter.left_percent).clamp(0.0, 100.0);
            let muted = theme.muted_foreground.opacity(0.8);
            if meter.reset_passed {
                return v_flex().w_full().gap(px(6.)).child(mono("reset — refresh to update", muted, cx));
            }
            let hint = [meter.resets.clone(), age_label.clone()].into_iter().flatten().collect::<Vec<_>>().join(" · ");
            v_flex()
                .w_full()
                .gap(px(6.))
                .child(spread_row().child(mono("quota", theme.muted_foreground.opacity(0.7), cx)).child(div().flex_1()).child(mono(meter.left_text(), theme.foreground, cx)))
                .when(meter.has_bar(), |column| column.child(thin_meter((used / 100.0) as f32, meter_color(used, cx), cx)))
                .when(!hint.is_empty(), |column| column.child(mono(hint, muted, cx)))
        });
        let opener = v_flex()
            .id(SharedString::from(format!("account-open-{}", row.id)))
            .gap(px(14.))
            .cursor_pointer()
            .child(top)
            .children(quota)
            .when(!row.is_not_installed(), |opener| {
                opener.on_click(cx.listener(move |this, _, _, cx| {
                    agent::sounds::play(agent::sounds::Sound::Select);
                    this.accounts_ui.selected = Some(open_id.clone());
                    cx.notify();
                }))
            });
        card(cx)
            .w(px(CARD_MIN_WIDTH))
            .flex_grow(1.)
            .min_w_0()
            .px(px(22.))
            .py(px(18.))
            .gap(px(14.))
            .when(row.hidden, |card| card.opacity(0.55))
            .child(opener)
            .when_some(row.limit_message.clone().filter(|_| row.state == "down" && !row.hidden && !row.limited), |card, reason| card.child(mono(reason, cx.theme().danger, cx)))
            .child(div().flex_1())
            .child(self.render_card_footer(row, keeps_warm, cx))
            .into_any_element()
    }

    fn render_card_footer(&self, row: &AccountRow, keeps_warm: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        if row.is_not_installed() {
            return spread_row().child(mono("Adapter not installed", theme.muted_foreground.opacity(0.8), cx));
        }
        let hidden = row.hidden;
        let (enable_id, warm_id, sign_in_id) = (row.id.clone(), row.id.clone(), row.id.clone());
        let labelled = |switch: Switch, label: &'static str| h_flex().gap(px(7.)).items_center().child(switch).child(div().text_size(ui::synara::ui_sm_size(cx)).text_color(theme.muted_foreground).child(label));
        let on_switch = Switch::new(SharedString::from(format!("account-switch-{}", row.id))).checked(!hidden).on_click(cx.listener(move |this, _, _, cx| {
            agent::sounds::play(agent::sounds::Sound::Toggle);
            this.set_account_hidden(&enable_id, !hidden);
            cx.notify();
        }));
        let warm_switch = Switch::new(SharedString::from(format!("account-warm-{}", row.id))).checked(keeps_warm).on_click(cx.listener(move |this, _, _, cx| {
            agent::sounds::play(agent::sounds::Sound::Toggle);
            this.hub.send(HubCall::SetKeepWarm { agent_id: warm_id.clone(), on: !keeps_warm });
            cx.notify();
        }));
        let retry_id = row.id.clone();
        let stopped = row.state == "down" && !hidden;
        let right = if stopped && !row.needs_sign_in() {
            Button::new(SharedString::from(format!("account-retry-{}", row.id))).outline().h(CONTROL_HEIGHT).label("Retry").on_click(cx.listener(move |this, _, _, _| this.hub.send(HubCall::RestartAgent { agent_id: retry_id.clone() }))).into_any_element()
        } else if row.needs_sign_in() {
            Button::new(SharedString::from(format!("account-signin-{}", row.id))).outline().h(CONTROL_HEIGHT).label("Log in again").on_click(cx.listener(move |this, _, _, cx| this.open_account_login(&sign_in_id, cx))).into_any_element()
        } else {
            mono(format!("{} turns today", row.turns_today), theme.muted_foreground.opacity(0.8), cx).into_any_element()
        };
        spread_row().flex_wrap().gap_x(px(18.)).gap_y(px(8.)).child(labelled(on_switch, "On")).child(labelled(warm_switch, "Keep warm")).child(div().flex_1()).child(right)
    }
}
