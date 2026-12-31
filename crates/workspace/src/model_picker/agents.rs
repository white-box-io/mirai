//! The agents on the left, each with a square per account (lit = ready), and the shown agent's accounts in a strip.

use agent::sounds::{Sound, play};
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ui::kit::tokens::corner;

use super::ModelPicker;
use super::data::{Account, AgentGroup};

const AGENTS_WIDTH: Pixels = px(184.);
/// More accounts than this show as a number.
const SQUARES_SHOWN: usize = 5;

fn account_squares(accounts: &[Account], cx: &App) -> Div {
    let theme = cx.theme();
    if accounts.len() > SQUARES_SHOWN {
        let ready = accounts.iter().filter(|account| account.is_ready()).count();
        return div().flex_none().font_family(theme.mono_font_family.clone()).text_size(px(11.5)).text_color(::theme::palette(cx).text_muted).child(format!("{ready}/{}", accounts.len()));
    }
    let mut ready_first: Vec<bool> = accounts.iter().map(Account::is_ready).collect();
    ready_first.sort_by_key(|ready| !ready);
    let squares = ready_first.into_iter().map(|ready| div().size(px(4.)).rounded(corner(1.)).bg(theme.foreground.opacity(if ready { 0.85 } else { 0.2 })));
    h_flex().flex_none().gap(px(3.)).children(squares)
}

impl ModelPicker {
    pub(super) fn render_agents(&self, groups: &[AgentGroup], shown_provider: &str, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let palette = ::theme::palette(cx);
        let best_free = self.best_free.then(|| {
            let picked = matches!(&self.target, super::Target::Draft { choice, .. } if choice.agent_id.is_none());
            h_flex()
                .id("picker-best-free")
                .h(px(38.))
                .flex_none()
                .px(px(10.))
                .gap(px(10.))
                .items_center()
                .rounded(corner(9.))
                .cursor_pointer()
                .text_color(if picked { palette.text } else { palette.text_muted })
                .when(picked, |row| row.bg(palette.menu_selected).font_weight(FontWeight::MEDIUM))
                .when(!picked, |row| row.hover(|style| style.bg(palette.menu_hover)))
                .child(ui::mirai_icon("cpu").text_color(palette.text_muted))
                .child(div().flex_1().min_w_0().truncate().child("Best free"))
                .on_click(cx.listener(|this, _, window, cx| {
                    play(Sound::Select);
                    this.change_draft(|_| mmwm::data::draft_choice::DraftChoice::default(), cx);
                    this.close(window, cx);
                    cx.notify();
                }))
                .into_any_element()
        });
        let rows: Vec<AnyElement> = best_free.into_iter().chain(groups
            .iter()
            .map(|group| {
                let shown = group.provider == shown_provider;
                let provider = group.provider.clone();
                h_flex()
                    .id(SharedString::from(format!("picker-agent-{}", group.provider)))
                    .h(px(38.))
                    .flex_none()
                    .px(px(10.))
                    .gap(px(10.))
                    .items_center()
                    .rounded(corner(9.))
                    .cursor_pointer()
                    .text_color(if shown { palette.text } else { palette.text_muted })
                    .when(shown, |row| row.bg(palette.menu_selected).font_weight(FontWeight::MEDIUM))
                    .when(!shown, |row| row.hover(|style| style.bg(palette.menu_hover)))
                    .child(ui::brand_icon(&group.provider, px(18.), &theme))
                    .child(div().flex_1().min_w_0().truncate().child(super::agent_label(&group.provider)))
                    .child(account_squares(&group.accounts, cx))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        play(Sound::Select);
                        this.agent_provider = Some(provider.clone());
                        this.account_id = None;
                        cx.notify();
                    }))
                    .into_any_element()
            }))
            .collect();
        v_flex().id("picker-agents").w(AGENTS_WIDTH).h_full().flex_none().p(px(6.)).gap(px(2.)).overflow_y_scroll().border_r_1().border_color(palette.menu_line).children(rows)
    }

    pub(super) fn render_accounts(&self, group: Option<&AgentGroup>, shown_account: &str, running: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let palette = ::theme::palette(cx);
        let accounts = group.map(|group| group.accounts.as_slice()).unwrap_or_default();
        let tabs: Vec<AnyElement> = accounts
            .iter()
            .map(|account| {
                let shown = account.id == shown_account;
                let account_id = account.id.clone();
                let state_color = if account.needs_sign_in {
                    palette.text_muted
                } else if account.limited {
                    palette.amber
                } else {
                    palette.green
                };
                let underline = shown.then(|| div().absolute().left(px(10.)).right(px(10.)).bottom_0().h(px(2.)).rounded(corner(2.)).bg(palette.text));
                v_flex()
                    .id(SharedString::from(format!("picker-account-{}", account.id)))
                    .relative()
                    .h_full()
                    .min_w(px(88.))
                    .flex_none()
                    .px(px(12.))
                    .gap(px(1.))
                    .justify_center()
                    .cursor_pointer()
                    .text_color(if shown { palette.text } else { palette.text_muted })
                    .when(!shown, |tab| tab.hover(|style| style.text_color(palette.text)))
                    .child(div().whitespace_nowrap().child(account.short_name()))
                    .child(div().whitespace_nowrap().font_family(theme.mono_font_family.clone()).text_size(px(11.)).line_height(px(14.)).text_color(state_color).child(account.state_line()))
                    .children(underline)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        play(Sound::TabSwitch);
                        this.show_account(account_id.clone(), window, cx);
                        if !running {
                            this.move_to_account(account_id.clone(), cx);
                        }
                    }))
                    .into_any_element()
            })
            .collect();
        h_flex().id("picker-accounts").h(px(52.)).w_full().flex_none().px(px(8.)).pt(px(6.)).gap(px(2.)).items_stretch().overflow_x_scroll().border_b_1().border_color(palette.menu_line).children(tabs)
    }
}
