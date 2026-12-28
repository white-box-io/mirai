//! One account's editor in Settings → Accounts: a back button and path, the logo and a two-tone
//! sentence, Restart and Stop, figure cards for quota and turns, then Identity, Running, Sign-in and
//! Remove as cards of rows in two columns.

use gpui_kit::component::button::Button;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use hub::HubCall;

use crate::MiraiWindow;
use crate::accounts_cards::provider_stats;
use ui::kit::accounts::{figure_card, meter_color, mono};
use ui::kit::settings::settings_page_header;
use crate::accounts_view::{AccountRow, provider_label};
use crate::settings_kit::CONTROL_HEIGHT;

/// "Running and warm, the default for new threads."
fn status_sentence(row: &AccountRow, keeps_warm: bool) -> String {
    let mut sentence = match row.status_headline().as_str() {
        "Ready" | "Working" | "Starting" if keeps_warm => "Running and warm".to_string(),
        "Ready" | "Working" | "Starting" => "Running".to_string(),
        "Frozen" | "Stopped" => "Sleeping until a task needs it".to_string(),
        "Disabled" => "Turned off".to_string(),
        other => other.to_string(),
    };
    if row.is_default {
        sentence.push_str(", the default for new threads");
    }
    sentence.push('.');
    sentence
}

impl MiraiWindow {
    pub(crate) fn render_account_detail(&mut self, row: &AccountRow, keep_warm: &[String], cx: &mut Context<Self>) -> AnyElement {
        let keeps_warm = keep_warm.contains(&row.id);
        let left = v_flex().flex_1().min_w(px(320.)).gap(px(32.)).child(self.render_identity_section(row, cx)).child(self.render_running_section(row, keeps_warm, cx));
        let right = v_flex().flex_1().min_w(px(320.)).gap(px(32.)).child(self.render_sign_in_section(row, cx)).child(self.render_remove_section(row, cx));
        v_flex()
            .w_full()
            .gap(px(28.))
            .child(self.render_detail_path(row, cx))
            .child(self.render_detail_header(row, keeps_warm, cx))
            .child(self.render_detail_figures(row, cx))
            .child(h_flex().w_full().flex_wrap().items_start().gap_6().child(left).child(right))
            .into_any_element()
    }

    fn render_detail_path(&self, row: &AccountRow, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let back = Button::new("account-back").outline().h(CONTROL_HEIGHT).icon(ui::mirai_icon("chevron-left")).label("Accounts").on_click(cx.listener(|this, _, _, cx| {
            this.accounts_ui.selected = None;
            cx.notify();
        }));
        let (title, _) = row.title_and_identity();
        h_flex().gap_3().items_center().child(back).child(div().text_size(ui::synara::ui_sm_size(cx)).text_color(theme.muted_foreground).child(format!("{}  /  {title}", provider_label(&row.provider))))
    }

    fn render_detail_header(&self, row: &AccountRow, keeps_warm: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let (title, identity) = row.title_and_identity();
        let mut facts = vec![if identity.is_empty() { row.id.clone() } else { identity }];
        facts.extend(row.plan());
        if row.is_running() && row.ram_mb > 0 {
            facts.push(format!("{} MB", row.ram_mb));
        }
        let restart_id = row.id.clone();
        let run_id = row.id.clone();
        let running = row.is_running();
        let actions = h_flex()
            .gap_2()
            .when(!row.hidden, |actions| {
                actions
                    .child(Button::new("account-restart").outline().h(CONTROL_HEIGHT).icon(ui::mirai_icon("refresh")).label("Restart").on_click(cx.listener(move |this, _, _, _| this.hub.send(HubCall::RestartAgent { agent_id: restart_id.clone() }))))
                    .child(Button::new("account-run").outline().h(CONTROL_HEIGHT).icon(ui::mirai_icon(if running { "square" } else { "play" })).label(if running { "Stop" } else { "Start" }).on_click(cx.listener(move |this, _, _, cx| {
                        this.toggle_account_running(run_id.clone(), running);
                        cx.notify();
                    })))
            });
        let about = h_flex()
            .w_full()
            .gap_3()
            .items_start()
            .child(ui::brand_icon(&row.provider, px(24.), &theme))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(div().text_size(ui::kit::tokens::text_ui(cx)).child(status_sentence(row, keeps_warm)))
                    .child(mono(facts.join(" · "), theme.muted_foreground, cx).truncate())
                    .when_some(row.limited.then(|| row.limit_message.clone()).flatten(), |column, reason| column.child(div().text_size(ui::kit::tokens::text_ui(cx)).text_color(theme.warning).child(reason))),
            );
        v_flex().w_full().gap_3().child(settings_page_header(title, "", actions, cx)).child(about)
    }

    fn render_detail_figures(&mut self, row: &AccountRow, cx: &mut Context<Self>) -> Div {
        let scorecard = self.accounts_ui.scorecard();
        let mut figures = h_flex().w_full().flex_wrap().gap_3();
        for meter in row.quota_meters() {
            let used = (100.0 - meter.left_percent).clamp(0.0, 100.0);
            let window_name = if meter.label.ends_with('h') { format!("{}-hour window", meter.label.trim_end_matches('h')) } else { meter.label.to_lowercase() };
            if meter.reset_passed {
                figures = figures.child(figure_card("—".into(), &window_name, None, "reset — refresh to update".into(), cx));
                continue;
            }
            let reset_hint = meter.resets.clone().unwrap_or_else(|| "reset time unknown".into());
            let hint = match row.quota_age_label() {
                Some(age) => format!("{reset_hint} · {age}"),
                None => reset_hint,
            };
            figures = figures.child(figure_card(meter.left_text(), &window_name, meter.has_bar().then(|| ((used / 100.0) as f32, meter_color(used, cx))), hint, cx));
        }
        figures = figures.child(figure_card(row.turns_today.to_string(), "turns today", None, "since midnight".into(), cx));
        if let Some((_, _, seconds)) = provider_stats(&scorecard, &row.provider) {
            figures = figures.child(figure_card(format!("{seconds:.0} s"), "a turn", None, "30-day average".into(), cx));
        }
        figures
    }
}
