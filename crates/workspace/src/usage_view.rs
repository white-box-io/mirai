//! Usage page, laid out like T3's: period and metric toggles, a big total, each provider's share, a daily chart
//! stacked by provider, totals, and a breakdown by model or by day. Data: `usage` crate (tools' own logs).

use gpui_kit::component::scroll::ScrollableElement as _;
use std::sync::atomic::{AtomicU32, Ordering};

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{Disableable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ui::kit::shell::icon_button::small_icon_button;
use ui::kit::tokens;
use usage::Report;

use crate::MiraiWindow;
use crate::drawer::card;
use crate::settings_kit::{segment, segment_track};

const PERIODS: [(u32, &str); 3] = [(7, "7d"), (14, "14d"), (30, "30d")];
/// Below this page width the worker table keeps only worker and total.
const NARROW_BELOW: f32 = 560.;
static PAGE_WIDTH: AtomicU32 = AtomicU32::new(0);

/// Page state kept between draws.
pub(crate) struct UsageState {
    pub report: Option<Report>,
    pub days: u32,
    pub show_cost: bool,
    pub by_model: bool,
    pub loading: bool,
    pub error: Option<String>,
    /// Unix seconds of the last good read, for "Last updated … refresh failed".
    pub last_read_at: Option<u64>,
}

impl Default for UsageState {
    fn default() -> Self {
        Self { report: None, days: 14, show_cost: true, by_model: true, loading: false, error: None, last_read_at: None }
    }
}

fn provider_color(provider: &str) -> Hsla {
    let hex = match provider {
        "claude" => 0xd97757,
        "codex" => 0x74ade8,
        "opencode" => 0xa1c181,
        _ => 0xb477cf,
    };
    rgb(hex).into()
}

fn provider_label(provider: &str) -> &str {
    match provider {
        "claude" => "Claude Code",
        other => crate::accounts_view::provider_label(other),
    }
}

fn shell_savings_line() -> String {
    let totals = compress::cli::gain::logged_totals();
    format!("Tokens saved in Claude's shell commands: {} over {} runs (mirai-compress gain for details)", format_tokens(totals.tokens_saved()), totals.runs)
}

pub fn format_tokens(tokens: u64) -> String {
    match tokens {
        0..1_000 => tokens.to_string(),
        1_000..1_000_000 => format!("{:.1}K", tokens as f64 / 1e3),
        1_000_000..1_000_000_000 => format!("{:.1}M", tokens as f64 / 1e6),
        _ => format!("{:.2}B", tokens as f64 / 1e9),
    }
}

pub fn format_usd(cost: f64) -> String {
    let cents = format!("{cost:.2}");
    let (whole, fraction) = cents.split_once('.').unwrap_or((&cents, "00"));
    let mut grouped = String::new();
    for (index, digit) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    format!("${grouped}.{fraction}")
}

fn percent(part: f64, whole: f64) -> String {
    if whole <= 0.0 { "0%".into() } else { format!("{:.0}%", part / whole * 100.0) }
}

impl MiraiWindow {
    pub(crate) fn open_usage(&mut self, cx: &mut Context<Self>) {
        self.page = crate::Page::Usage;
        if self.usage.report.is_none() {
            self.refresh_usage(cx);
        }
        cx.notify();
    }

    pub(crate) fn refresh_usage(&mut self, cx: &mut Context<Self>) {
        if self.usage.loading {
            return;
        }
        self.usage.loading = true;
        let days = self.usage.days;
        let work = cx.background_executor().spawn(async move { usage::refresh().and_then(|_| usage::report(days)) });
        cx.spawn(async move |this, cx| {
            let outcome = work.await;
            let _ = this.update(cx, |this, cx| {
                this.usage.loading = false;
                match outcome {
                    Ok(report) => {
                        this.usage.report = Some(report);
                        this.usage.last_read_at = Some(agent::quota::now_seconds());
                        this.usage.error = None;
                    }
                    Err(error) => this.usage.error = Some(format!("{error:#}")),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn render_usage_page(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = ::theme::palette(cx);
        let state = &self.usage;
        let mut periods = segment_track(cx);
        for (days, label) in PERIODS {
            periods = periods.child(segment(SharedString::from(format!("usage-days-{days}")), state.days == days, cx).child(label).on_click(cx.listener(move |this, _, _, cx| {
                this.usage.days = days;
                this.refresh_usage(cx);
            })));
        }
        let metric_toggle = segment_track(cx)
            .child(segment("usage-cost", state.show_cost, cx).child("Cost").on_click(cx.listener(|this, _, _, cx| {
                this.usage.show_cost = true;
                cx.notify();
            })))
            .child(segment("usage-tokens", !state.show_cost, cx).child("Tokens").on_click(cx.listener(|this, _, _, cx| {
                this.usage.show_cost = false;
                cx.notify();
            })));
        let header = h_flex()
            .gap_2()
            .flex_wrap()
            .items_center()
            .child(div().flex_1().min_w_0().text_size(tokens::text_ui_lg(cx)).font_weight(FontWeight::MEDIUM).text_color(palette.text).child("Usage"))
            .child(periods)
            .child(metric_toggle)
            .child(
                small_icon_button("usage-refresh", if state.loading { "loader" } else { "refresh" }, cx)
                    .tooltip("Read new log lines")
                    .disabled(state.loading)
                    .on_click(cx.listener(|this, _, _, cx| this.refresh_usage(cx))),
            );

        let body = match (&state.report, &state.error) {
            (None, Some(error)) => {
                let line = crate::api_keys_usage::failure_line(error);
                let retry = Button::new("usage-retry").outline().h(crate::settings_kit::CONTROL_HEIGHT).label("Retry").on_click(cx.listener(|this, _, _, cx| this.refresh_usage(cx)));
                crate::drawer::state_note("warning", line, Some(retry.into_any_element()), cx).into_any_element()
            }
            (Some(report), Some(error)) => {
                let note = match state.last_read_at {
                    Some(read_at) => crate::api_keys_usage::stale_line(read_at, agent::quota::now_seconds()),
                    None => crate::api_keys_usage::failure_line(error),
                };
                v_flex().gap_5().child(self.render_usage_failure(note, cx)).child(self.render_usage_report(report.clone(), cx)).into_any_element()
            }
            (None, None) => crate::drawer::loading_note("Reading Claude Code, Codex and OpenCode logs… (the first time takes a few seconds)", cx).into_any_element(),
            (Some(report), None) => self.render_usage_report(report.clone(), cx).into_any_element(),
        };
        let width_probe = canvas(
            move |bounds, window, cx| {
                let width = f32::from(bounds.size.width) as u32;
                let old = PAGE_WIDTH.swap(width, Ordering::Relaxed);
                let was_narrow = (old as f32) < NARROW_BELOW;
                let is_narrow = (width as f32) < NARROW_BELOW;
                if was_narrow != is_narrow || old == 0 {
                    let view = window.current_view();
                    window.defer(cx, move |_, cx| cx.notify(view));
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();
        div()
            .id("usage-page")
            .relative()
            .size_full()
            .overflow_y_scrollbar()
            .bg(palette.panel)
            .text_color(palette.text)
            .child(width_probe)
            .child(v_flex().w_full().p_5().gap_5().child(header).child(body))
    }

    fn render_usage_failure(&self, note: String, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let retry = Button::new("usage-retry").ghost().label("Retry").on_click(cx.listener(|this, _, _, cx| this.refresh_usage(cx)));
        h_flex().gap_2().items_center().child(div().flex_1().min_w_0().child(ui::muted_row(note, cx))).child(retry)
    }

    fn render_usage_report(&self, report: Report, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = ::theme::palette(cx);
        let show_cost = self.usage.show_cost;
        let value_of = |totals: &usage_totals::Totals| if show_cost { totals.cost } else { totals.tokens() as f64 };
        let format_value = |value: f64| if show_cost { format_usd(value) } else { format_tokens(value as u64) };
        let total_value = value_of(&report.totals);

        let narrow = (PAGE_WIDTH.load(Ordering::Relaxed) as f32) < NARROW_BELOW && PAGE_WIDTH.load(Ordering::Relaxed) > 0;

        let summary = v_flex()
            .gap_1()
            .child(div().text_size(ui::kit::tokens::text_ui_xl(cx) * 1.5).font_weight(FontWeight::MEDIUM).child(format_value(total_value)))
            .child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text_muted).child(if show_cost {
                format!("{} tokens · API estimate", format_tokens(report.totals.tokens()))
            } else {
                format!("{} · API estimate", format_usd(report.totals.cost))
            }));

        let peak = report.days.iter().map(|day| value_of(&day.totals)).fold(0.0_f64, f64::max).max(f64::EPSILON);
        let chart_height: f32 = 140.0;
        let mut bars = h_flex().h(px(chart_height)).items_end().gap(px(3.)).border_b_1().border_color(palette.line);
        for day in &report.days {
            let value = value_of(&day.totals);
            let fill_height = (value / peak) as f32 * chart_height;
            let fill = div().w_full().h(px(if value > 0.0 { fill_height.max(2.0) } else { 0.0 })).rounded_t(px(3.)).bg(palette.accent);
            let bar_id = SharedString::from(format!("usage-bar-grow-{}-{}", day.day, self.usage.days));
            // Bars grow up from the base line when the period or the report changes.
            let fill = fill.with_animation(bar_id, Animation::new(ui::motion::PANE_ENTER).with_easing(ui::motion::easing(ui::motion::Easing::EaseOutCubic)), move |fill, progress| fill.opacity(progress.clamp(0., 1.)));
            let track = v_flex().size_full().justify_end().rounded_t(px(3.)).bg(palette.recess).child(fill);
            let label = format!("{} · {}", day.day, format_value(value));
            bars = bars.child(div().flex_1().min_w(px(2.)).h_full().id(SharedString::from(format!("bar-{}", day.day))).tooltip(move |window, cx| {
                gpui_kit::component::tooltip::Tooltip::new(label.clone()).build(window, cx)
            }).child(track));
        }
        let first_day = report.days.first().map(|day| day.day.clone()).unwrap_or_default();
        let last_day = report.days.last().map(|day| day.day.clone()).unwrap_or_default();
        let chart = v_flex()
            .w_full()
            .min_w_0()
            .gap_2()
            .child(div().text_size(ui::kit::tokens::text_ui(cx)).font_weight(FontWeight::MEDIUM).child(if show_cost { "Daily cost" } else { "Daily tokens" }))
            .child(bars)
            .child(h_flex().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text_muted).child(div().flex_1().child(first_day)).child(last_day));

        let workers = self.render_usage_workers(&report, narrow, cx);

        // Totals row.
        let metric = |label: &str, value: String| v_flex().flex_1().gap_1().child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text_muted).child(label.to_string())).child(div().text_size(ui::kit::tokens::text_ui_lg(cx)).font_weight(FontWeight::MEDIUM).child(value));
        let totals = h_flex()
            .gap_4()
            .child(metric("Processed tokens", format_tokens(report.totals.tokens())))
            .child(metric("Cached input", format_tokens(report.totals.cache_read)))
            .child(metric("Uncached input", format_tokens(report.totals.input + report.totals.cache_write)))
            .child(metric("Output", format_tokens(report.totals.output)))
            .child(metric("Cache savings", format_usd(report.totals.cache_savings)));

        v_flex()
            .gap_6()
            .child(v_flex().gap_4().child(summary).child(chart))
            .child(workers)
            .child(v_flex().gap_2().child(div().text_size(ui::kit::tokens::text_ui(cx)).font_weight(FontWeight::MEDIUM).child("Totals")).child(totals))
            .child(ui::muted_row(format!("Tokens saved by output shortening: {} in Mirai tools", compress::stats::snapshot().tokens_saved()), cx))
            .child(ui::muted_row(shell_savings_line(), cx))
            .child(self.render_usage_breakdown(&report, cx))
            .when(report.totals.unpriced_rows > 0, |page| {
                page.child(ui::muted_row(format!("{} records have no known price; set one in ~/.mirai/prices.json.", report.totals.unpriced_rows), cx))
            })
    }

    fn render_usage_workers(&self, report: &Report, narrow: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = ::theme::palette(cx);
        let show_cost = self.usage.show_cost;
        let cell = |width: f32, text: String| div().w(px(width)).flex_none().text_right().child(text);
        let header_cell = |width: f32, text: &str| cell(width, text.to_string()).text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text_muted);
        let mut header = h_flex()
            .gap_3()
            .py_1()
            .border_b_1()
            .border_color(palette.line)
            .child(div().flex_1().min_w_0().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text_muted).child("Worker"));
        if !narrow {
            header = header
                .child(header_cell(70., "Requests"))
                .child(header_cell(70., "Tokens in"))
                .child(header_cell(70., "Tokens out"))
                .child(header_cell(80., "Last used"));
        }
        header = header.child(header_cell(80., if show_cost { "Cost" } else { "Tokens" }));
        let mut table = v_flex().child(header);
        for provider in &report.providers {
            let totals = &provider.totals;
            let name = h_flex()
                .flex_1()
                .min_w_0()
                .gap_2()
                .items_center()
                .child(div().size(px(8.)).flex_none().rounded_full().bg(provider_color(&provider.provider)))
                .child(div().truncate().child(provider_label(&provider.provider).to_string()));
            let last_used = if provider.last_day.is_empty() { "-".to_string() } else { provider.last_day.clone() };
            let total = if show_cost { format_usd(totals.cost) } else { format_tokens(totals.tokens()) };
            let mut line = h_flex().gap_3().py_2().items_center().text_size(ui::kit::tokens::text_ui(cx)).border_b_1().border_color(palette.line).child(name);
            if !narrow {
                line = line
                    .child(cell(70., totals.requests.to_string()))
                    .child(cell(70., format_tokens(totals.input + totals.cache_read + totals.cache_write)))
                    .child(cell(70., format_tokens(totals.output)))
                    .child(cell(80., last_used).text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text_muted));
            }
            table = table.child(line.child(cell(80., total).font_weight(FontWeight::MEDIUM)));
        }
        v_flex().gap_2().child(div().text_size(ui::kit::tokens::text_ui(cx)).font_weight(FontWeight::MEDIUM).child("Workers")).child(card(cx).px(px(12.)).py(px(4.)).child(table))
    }

    fn render_usage_breakdown(&self, report: &Report, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = ::theme::palette(cx);
        let show_cost = self.usage.show_cost;
        let by_model = self.usage.by_model;
        let header = h_flex()
            .gap_2()
            .items_center()
            .child(div().flex_1().text_size(ui::kit::tokens::text_ui(cx)).font_weight(FontWeight::MEDIUM).child("Breakdown"))
            .child(
                segment_track(cx)
                    .child(segment("usage-by-model", by_model, cx).child("Model").on_click(cx.listener(|this, _, _, cx| {
                        this.usage.by_model = true;
                        cx.notify();
                    })))
                    .child(segment("usage-by-day", !by_model, cx).child("Day").on_click(cx.listener(|this, _, _, cx| {
                        this.usage.by_model = false;
                        cx.notify();
                    }))),
            );
        let row = |cells: Vec<AnyElement>| {
            let mut line = h_flex().gap_4().py_2().items_center().border_b_1().border_color(palette.line).text_size(ui::kit::tokens::text_ui(cx));
            for cell in cells {
                line = line.child(cell);
            }
            line
        };
        let right = |width: f32, text: String| div().w(px(width)).flex_none().text_right().child(text).into_any_element();
        let mut table = v_flex().child(
            h_flex()
                .gap_4()
                .py_1()
                .text_size(ui::kit::tokens::text_ui_sm(cx))
                .text_color(palette.text_muted)
                .border_b_1()
                .border_color(palette.line)
                .child(div().flex_1().child(if by_model { "Model" } else { "Day" }))
                .child(div().w(px(90.)).text_right().child("Cost"))
                .child(div().w(px(70.)).text_right().child("Share"))
                .child(div().w(px(90.)).text_right().child("Tokens")),
        );
        let total = if show_cost { report.totals.cost } else { report.totals.tokens() as f64 };
        if by_model {
            let peak = report.models.iter().map(|model| if show_cost { model.totals.cost } else { model.totals.tokens() as f64 }).fold(0.0_f64, f64::max).max(f64::EPSILON);
            for model in report.models.iter().take(40) {
                let value = if show_cost { model.totals.cost } else { model.totals.tokens() as f64 };
                let name = v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(h_flex().gap_2().items_center().child(div().size(px(7.)).rounded_full().bg(provider_color(&model.provider))).child(div().truncate().child(model.model.clone())))
                    .child(div().h(px(2.)).w(px(180.)).child(div().h_full().rounded_full().bg(provider_color(&model.provider)).w(relative((value / peak) as f32))))
                    .into_any_element();
                table = table.child(row(vec![name, right(90., format_usd(model.totals.cost)), right(70., percent(value, total)), right(90., format_tokens(model.totals.tokens()))]));
            }
        } else {
            for day in report.days.iter().rev().filter(|day| day.totals.tokens() > 0) {
                let value = if show_cost { day.totals.cost } else { day.totals.tokens() as f64 };
                table = table.child(row(vec![
                    div().flex_1().child(day.day.clone()).into_any_element(),
                    right(90., format_usd(day.totals.cost)),
                    right(70., percent(value, total)),
                    right(90., format_tokens(day.totals.tokens())),
                ]));
            }
        }
        if report.totals.tokens() == 0 {
            table = table.child(ui::muted_row("No activity in this window.", cx).py_4());
        }
        v_flex().gap_2().child(header).child(card(cx).px(px(12.)).py(px(4.)).child(table))
    }
}

/// Re-export so the closures above can name the totals type.
mod usage_totals {
    pub use usage::Totals;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn numbers_read_well() {
        assert_eq!(format_tokens(950), "950");
        assert_eq!(format_tokens(4_165_586_504), "4.17B");
        assert_eq!(format_usd(2252.17), "$2,252.17");
        assert_eq!(format_usd(1_234_567.0), "$1,234,567.00");
        assert_eq!(format_usd(0.22), "$0.22");
        assert_eq!(percent(1.0, 4.0), "25%");
    }
}
