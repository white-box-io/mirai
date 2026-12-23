//! The composer's two pickers, drawn like the main window's. Left: on a thread, the main window's own model
//! chip and three-column picker (agent, account, model, thinking); on Home, the account a new chat starts on.
//! Right: the session's access mode.

use composer_input::composer_kit;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::h_flex;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::*;
use hub::HubCall;

use crate::MmwmWindow;
use crate::look;

/// One account Home can start on.
struct HomeAccount {
    id: String,
    name: String,
    provider: String,
    checked: bool,
}

/// `Codex 03 · someone@mail.com` → `Codex 03`: the pill and menu show the account name only.
fn short_account_name(display_name: &str) -> String {
    display_name.split(" · ").next().unwrap_or(display_name).to_string()
}

/// What the right pill shows and offers: (mode id, name, checked).
struct AccessChoice {
    label: String,
    modes: Vec<(String, String, bool)>,
}

impl MmwmWindow {
    fn home_accounts(&self) -> (Vec<HomeAccount>, String, String) {
        let hub = self.hub.read();
        let chosen = self.home_agent.as_deref().and_then(|agent_id| hub.pool.index_of(agent_id)).unwrap_or(hub.default_agent);
        let mut accounts: Vec<HomeAccount> = hub
            .pool
            .all_agents()
            .iter()
            .enumerate()
            .filter(|(_, slot)| !slot.hidden.load(std::sync::atomic::Ordering::Relaxed))
            .map(|(index, slot)| HomeAccount { id: slot.spec.id.clone(), name: short_account_name(&slot.spec.display_name), provider: slot.spec.provider.clone(), checked: index == chosen })
            .collect();
        // One heading per provider in the menu: keep each provider's accounts together, in pool order.
        accounts.sort_by(|left, right| left.provider.cmp(&right.provider));
        let (provider, label) = accounts.iter().find(|account| account.checked).map(|account| (account.provider.clone(), account.name.clone())).unwrap_or_else(|| (String::new(), "Default account".into()));
        (accounts, provider, label)
    }

    fn access_choice(&self) -> AccessChoice {
        let hub = self.hub.read();
        let Some(thread) = self.page().thread_id().and_then(|thread_id| hub.thread(thread_id)) else {
            return AccessChoice { label: "Default access".into(), modes: Vec::new() };
        };
        let current = thread.current_mode.clone().unwrap_or_default();
        let label = thread.modes.iter().find(|mode| mode.id == current).map(|mode| mode.name.clone()).unwrap_or_else(|| "Default access".into());
        AccessChoice { label, modes: thread.modes.iter().map(|mode| (mode.id.clone(), mode.name.clone(), mode.id == current)).collect() }
    }

    pub(super) fn render_model_picker(&self, cx: &mut Context<Self>) -> AnyElement {
        if let Some(thread_id) = self.page().thread_id()
            && let Some(chip) = crate::model_chip(thread_id, cx)
        {
            return chip;
        }
        self.render_account_picker(cx).into_any_element()
    }

    /// Home: the account pill, grouped by provider like the main window's picker.
    fn render_account_picker(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let (accounts, provider, label) = self.home_accounts();
        let mark = if provider.is_empty() { div().into_any_element() } else { composer_kit::provider_mark(&provider, &theme) };
        let content = h_flex()
            .min_w_0()
            .gap(px(6.))
            .items_center()
            .text_size(px(14.))
            .child(mark)
            .child(div().min_w_0().truncate().text_color(theme.foreground).child(label))
            .child(ui::mirai_icon("chevron-down").text_color(theme.muted_foreground));
        let view = cx.entity();
        composer_kit::pill("mmwm-account-pill", true, &theme).child(content).tooltip("Account the new thread starts on").dropdown_menu_with_anchor(Anchor::BottomLeft, move |mut menu, _, _| {
            let mut last_provider = String::new();
            for account in &accounts {
                if account.provider != last_provider {
                    menu = menu.label(provider_title(&account.provider));
                    last_provider = account.provider.clone();
                }
                let (view, agent_id) = (view.clone(), account.id.clone());
                menu = menu.item(PopupMenuItem::new(account.name.clone()).checked(account.checked).on_click(move |_, _, cx| {
                    view.update(cx, |this, cx| {
                        this.home_agent = Some(agent_id.clone());
                        cx.notify();
                    })
                }));
            }
            ui::picker_menu(menu)
        })
    }

    /// Home only: where the new thread works. Off by default; a worktree is made only when you pick it.
    pub(super) fn render_place_picker(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.page().thread_id().is_some() {
            return None;
        }
        let theme = cx.theme().clone();
        let own = self.home_worktree;
        let label = if own { "New worktree" } else { "This folder" };
        let content = h_flex().gap(px(6.)).items_center().child(ui::mirai_icon(if own { "branch" } else { "folder" }).size(px(14.)).text_color(look::muted(cx))).child(composer_kit::mode_chip_content(label.into(), &theme));
        let view = cx.entity();
        let pill = composer_kit::pill("mmwm-place", false, &theme).child(content).tooltip("Where the new thread works").dropdown_menu_with_anchor(Anchor::BottomRight, move |menu, _, _| {
            let (here, worktree) = (view.clone(), view.clone());
            ui::picker_menu(
                menu.item(PopupMenuItem::new("This folder").checked(!own).on_click(move |_, _, cx| here.update(cx, |this, cx| {
                    this.home_worktree = false;
                    cx.notify();
                })))
                .item(PopupMenuItem::new("New worktree (own branch and folder)").checked(own).on_click(move |_, _, cx| worktree.update(cx, |this, cx| {
                    this.home_worktree = true;
                    cx.notify();
                }))),
            )
        });
        Some(pill.into_any_element())
    }

    pub(super) fn render_access_picker(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let AccessChoice { label, modes } = self.access_choice();
        let thread_id = self.page().thread_id().map(String::from);
        let hub = self.hub.clone();
        let content = h_flex().gap(px(6.)).items_center().child(ui::mirai_icon("shield").size(px(14.)).text_color(look::muted(cx))).child(composer_kit::mode_chip_content(label, &theme));
        composer_kit::pill("mmwm-access", false, &theme).child(content).tooltip("Permission mode").dropdown_menu_with_anchor(Anchor::BottomRight, move |mut menu, _, _| {
            if modes.is_empty() {
                menu = menu.label("This agent has one access mode");
            }
            for (mode_id, name, checked) in &modes {
                let (hub, mode_id, thread_id) = (hub.clone(), mode_id.clone(), thread_id.clone());
                menu = menu.item(PopupMenuItem::new(name.clone()).checked(*checked).on_click(move |_, _, _| {
                    if let Some(thread_id) = &thread_id {
                        hub.send(HubCall::ThreadSetMode { thread_id: thread_id.clone(), mode_id: mode_id.clone() });
                    }
                }));
            }
            ui::picker_menu(menu)
        })
    }
}

/// `codex` → `Codex`, for the menu's group headings.
fn provider_title(provider: &str) -> String {
    let mut letters = provider.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn account_names_drop_the_email() {
        assert_eq!(short_account_name("Codex 03 · someone@example.com"), "Codex 03");
        assert_eq!(short_account_name("kiro"), "kiro");
        assert_eq!(provider_title("codex"), "Codex");
    }
}
