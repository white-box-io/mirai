//! The agents on the left, each with a dot per account (lit = ready), and the shown agent's accounts in a strip.

use agent::sounds::{Sound, play};
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::ModelPicker;
use super::data::{Account, AgentGroup};

const AGENTS_WIDTH: Pixels = px(184.);
/// More accounts than this show as a number.
const DOTS_SHOWN: usize = 8;

fn account_dots(accounts: &[Account], theme: &gpui_kit::component::theme::Theme) -> Div {
    if accounts.len() > DOTS_SHOWN {
        let ready = accounts.iter().filter(|account| account.is_ready()).count();
        return div().flex_none().font_family(theme.mono_font_family.clone()).text_size(px(ui::kit::scale::TypeStyle::Caption.base_px())).text_color(theme.muted_foreground).child(format!("{ready}/{}", accounts.len()));
    }
    let mut ready_first: Vec<bool> = accounts.iter().map(Account::is_ready).collect();
    ready_first.sort_by_key(|ready| !ready);
    let dots = ready_first.into_iter().map(|ready| div().size(px(4.)).bg(theme.foreground.opacity(if ready { 0.9 } else { 0.24 })));
    h_flex().flex_none().gap(px(3.)).children(dots)
}

impl ModelPicker {
    pub(super) fn render_agents(&self, groups: &[AgentGroup], shown_provider: &str, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let rows: Vec<AnyElement> = groups
            .iter()
            .map(|group| {
                let shown = group.provider == shown_provider;
                let provider = group.provider.clone();
                h_flex()
                    .id(SharedString::from(format!("picker-agent-{}", group.provider)))
                    .h(px(40.))
                    .flex_none()
                    .px(px(16.))
                    .gap(px(12.))
                    .items_center()
                    .cursor_pointer()
                    .text_color(if shown { theme.foreground } else { theme.muted_foreground })
                    .when(shown, |row| row.bg(theme.foreground.opacity(0.08)))
                    .when(!shown, |row| row.hover(|style| style.bg(theme.foreground.opacity(0.05))))
                    .child(ui::brand_icon(&group.provider, px(18.), &theme))
                    .child(div().flex_1().min_w_0().truncate().child(super::agent_label(&group.provider)))
                    .child(account_dots(&group.accounts, &theme))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        play(Sound::Select);
                        this.agent_provider = Some(provider.clone());
                        this.account_id = None;
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect();
        v_flex().id("picker-agents").w(AGENTS_WIDTH).h_full().flex_none().py(px(8.)).overflow_y_scroll().border_r_1().border_color(ui::synara::hairline(&theme)).children(rows)
    }

    pub(super) fn render_accounts(&self, group: Option<&AgentGroup>, shown_account: &str, running: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let accounts = group.map(|group| group.accounts.as_slice()).unwrap_or_default();
        let tabs: Vec<AnyElement> = accounts
            .iter()
            .map(|account| {
                let shown = account.id == shown_account;
                let account_id = account.id.clone();
                let state_color = if account.limited && !account.needs_sign_in { theme.warning } else { theme.muted_foreground };
                let underline = shown.then(|| div().absolute().left_0().right_0().bottom_0().h(px(2.)).bg(theme.foreground));
                v_flex()
                    .id(SharedString::from(format!("picker-account-{}", account.id)))
                    .relative()
                    .h_full()
                    .min_w(px(94.))
                    .flex_none()
                    .px(px(16.))
                    .gap(px(3.))
                    .justify_center()
                    .cursor_pointer()
                    .text_color(if shown { theme.foreground } else { theme.muted_foreground })
                    .when(!shown, |tab| tab.hover(|style| style.text_color(theme.foreground)))
                    .child(div().whitespace_nowrap().child(account.short_name()))
                    .child(div().font_family(theme.mono_font_family.clone()).text_size(ui::kit::scale::TypeStyle::Caption.size(cx)).text_color(state_color).child(account.state_word()))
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
        h_flex().id("picker-accounts").h(px(56.)).w_full().flex_none().items_stretch().overflow_x_scroll().border_b_1().border_color(ui::synara::hairline(&theme)).children(tabs)
    }
}
