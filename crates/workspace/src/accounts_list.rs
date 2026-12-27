//! Settings → Accounts list: the two-tone headline and actions, four figure cards, search and a
//! provider menu, then one section per provider with its account cards.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use hub::HubCall;

use ui::kit::accounts::{figure_card, spread_row};
use ui::kit::settings::settings_page_header;
use crate::accounts_view::{AccountRow, provider_label};
use crate::MiraiWindow;
use crate::settings_kit::{CONTROL_HEIGHT, empty_list};

/// Providers in the order their first account appears.
fn providers_in_order(rows: &[AccountRow]) -> Vec<String> {
    let mut providers: Vec<String> = Vec::new();
    for row in rows {
        if !providers.contains(&row.provider) {
            providers.push(row.provider.clone());
        }
    }
    providers
}

fn matches_search(row: &AccountRow, query: &str) -> bool {
    query.is_empty() || row.name.to_lowercase().contains(query) || row.id.to_lowercase().contains(query)
}

pub(crate) fn is_free(row: &AccountRow) -> bool {
    !row.hidden && !row.limited && row.state != "down" && !row.is_not_installed()
}

/// Claude (chat) always has a card: when the adapter is missing, a "not installed" one.
fn with_claude_chat_row(mut rows: Vec<AccountRow>) -> Vec<AccountRow> {
    if !rows.iter().any(|row| row.id == agent::settings::CLAUDE_CHAT_ID) {
        rows.push(AccountRow::not_installed(agent::settings::CLAUDE_CHAT_ID, "Claude (chat)", "claude"));
    }
    rows
}

impl MiraiWindow {
    pub(crate) fn render_accounts(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let (rows, keep_warm): (Vec<AccountRow>, Vec<String>) = {
            let hub = self.hub.read();
            (with_claude_chat_row(hub.agent_rows().iter().map(AccountRow::from_json).collect()), hub.keep_warm_accounts.clone())
        };
        if let Some(selected) = self.accounts_ui.selected.clone()
            && let Some(row) = rows.iter().find(|row| row.id == selected)
        {
            return self.render_account_detail(row, &keep_warm, cx);
        }

        let providers = providers_in_order(&rows);
        let query = self.settings_inputs.account_search.read(cx).value().trim().to_lowercase();
        let filter = self.accounts_ui.provider_filter.clone().filter(|provider| providers.contains(provider));
        let scorecard = self.accounts_ui.scorecard();
        let accents = agent::store::load_preferences().account_accents;

        let mut sections = v_flex().w_full().gap(px(44.));
        let mut any_shown = false;
        for provider in providers.iter().filter(|provider| filter.as_ref().is_none_or(|chosen| chosen == *provider)) {
            let in_group: Vec<&AccountRow> = rows.iter().filter(|row| &row.provider == provider && matches_search(row, &query)).collect();
            if in_group.is_empty() {
                continue;
            }
            let all_in_provider = rows.iter().filter(|row| &row.provider == provider).count();
            sections = sections.child(self.render_provider_section(provider, &in_group, all_in_provider, &scorecard, &keep_warm, &accents, cx));
            any_shown = true;
        }
        if rows.is_empty() {
            let add = Button::new("account-first").outline().h(CONTROL_HEIGHT).label("Add account").on_click(cx.listener(|this, _, window, cx| this.open_add_account(window, cx)));
            sections = sections.child(empty_list("users", "No accounts yet.", Some(add.into_any_element()), cx));
        } else if !any_shown {
            let clear = Button::new("account-search-clear").outline().h(CONTROL_HEIGHT).label("Clear search").on_click(cx.listener(|this, _, window, cx| {
                this.accounts_ui.provider_filter = None;
                this.settings_inputs.account_search.update(cx, |input, cx| input.set_value("", window, cx));
                cx.notify();
            }));
            sections = sections.child(empty_list("search", "No account matches.", Some(clear.into_any_element()), cx));
        }

        v_flex()
            .w_full()
            .gap(px(24.))
            .child(self.render_accounts_header(&rows, cx))
            .child(render_figures(&rows, providers.len(), cx))
            .child(self.render_accounts_filter(&rows, &providers, filter.as_deref(), cx))
            .child(sections)
            .child(div().pt(px(20.)).child(self.render_kaggle_section(cx)))
            .into_any_element()
    }

    fn render_accounts_header(&self, rows: &[AccountRow], cx: &mut Context<Self>) -> Div {
        let has_antigravity = rows.iter().any(|row| row.provider == "agy");
        let actions = h_flex()
            .gap_1()
            .flex_wrap()
            .items_center()
            .when(has_antigravity, |actions| {
                actions.child(
                    Button::new("account-agy-ssh")
                        .ghost()
                        .h(CONTROL_HEIGHT)
                        .label("SSH for Antigravity")
                        .tooltip("Copy the SSH keys your servers use into each Antigravity account user (one admin prompt)")
                        .on_click(cx.listener(|this, _, _, cx| this.share_ssh_with_antigravity(cx))),
                )
            })
            .child(Button::new("account-import").ghost().h(CONTROL_HEIGHT).label("Import directory").on_click(cx.listener(|this, _, _, _| {
                this.hub.read().notice.replace("Import directory is not available yet. Use Add account.".into());
            })))
            .child(Button::new("refresh-quotas").ghost().h(CONTROL_HEIGHT).label("Refresh quotas").on_click(cx.listener(|this, _, _, _| {
                this.hub.send(HubCall::RefreshQuotas);
                this.hub.read().notice.replace("asking Codex and Kiro accounts for their quota…".into());
            })))
            .child(Button::new("account-add").primary().h(CONTROL_HEIGHT).icon(ui::mirai_icon("plus")).label("Add account").on_click(cx.listener(|this, _, window, cx| this.open_add_account(window, cx))));
        settings_page_header("Accounts", "", actions, cx)
    }

    fn render_accounts_filter(&self, rows: &[AccountRow], providers: &[String], filter: Option<&str>, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let label = match filter {
            Some(provider) => provider_label(provider).to_string(),
            None => "All providers".to_string(),
        };
        let choices: Vec<(Option<String>, String)> = std::iter::once((None, format!("All providers  ·  {}", rows.len())))
            .chain(providers.iter().map(|provider| {
                let count = rows.iter().filter(|row| &row.provider == provider).count();
                (Some(provider.clone()), format!("{}  ·  {count}", provider_label(provider)))
            }))
            .collect();
        let view = cx.entity();
        let menu = Button::new("account-provider-filter").outline().h(CONTROL_HEIGHT).label(label).dropdown_caret(true).dropdown_menu(move |menu, _, _| {
            let mut menu = ui::picker_menu(menu);
            for (provider, text) in choices.clone() {
                let view = view.clone();
                menu = menu.item(PopupMenuItem::new(text).on_click(move |_, _, cx| {
                    view.update(cx, |this, cx| {
                        this.accounts_ui.provider_filter = provider.clone();
                        cx.notify();
                    });
                }));
            }
            menu
        });
        let search = Input::new(&self.settings_inputs.account_search).h(CONTROL_HEIGHT).cleanable(true).prefix(ui::mirai_icon("search").small().text_color(theme.muted_foreground));
        spread_row().child(div().w(px(260.)).max_w_full().child(search)).child(menu)
    }
}

fn render_figures(rows: &[AccountRow], provider_count: usize, cx: &App) -> Div {
    let running = rows.iter().filter(|row| row.is_running()).count();
    let free = rows.iter().filter(|row| is_free(row)).count();
    let limited = rows.iter().filter(|row| row.limited && !row.hidden).count();
    let providers_hint = if provider_count == 1 { "one provider".to_string() } else { format!("across {provider_count} providers") };
    h_flex()
        .w_full()
        .flex_wrap()
        .items_stretch()
        .gap_3()
        .child(figure_card(rows.len().to_string(), "accounts", None, providers_hint, cx))
        .child(figure_card(running.to_string(), "running", None, "warm and ready".into(), cx))
        .child(figure_card(free.to_string(), "free now", None, "can take a task".into(), cx))
        .child(figure_card(limited.to_string(), "at a limit", None, "back after reset".into(), cx))
}
