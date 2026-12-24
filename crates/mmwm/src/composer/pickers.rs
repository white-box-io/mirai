//! The composer's chips on the left: on a thread the shared model chip and its picker, on Home the account a new
//! thread starts on and where it works. Chips are 30 high, 8 px inside, with no arrow.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::h_flex;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::*;

use crate::MmwmWindow;
use crate::kit::{Sound, play, provider_logo};
use crate::look;

pub(super) fn chip(id: &'static str, icon: AnyElement, label: impl Into<SharedString>, color: Hsla) -> Button {
    let content = h_flex().gap(px(8.)).items_center().child(icon).child(div().text_size(look::TEXT_UI).text_color(color).child(label.into()));
    Button::new(id).ghost().h(px(30.)).px(px(8.)).child(content)
}

pub(super) fn chip_icon(name: &'static str, cx: &App) -> AnyElement {
    ui::mirai_icon(name).size(px(15.)).text_color(look::muted(cx)).into_any_element()
}

/// `codex` → `Codex`, for the menu's group headings.
fn provider_title(provider: &str) -> String {
    let mut letters = provider.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

impl MmwmWindow {
    pub(super) fn render_model_picker(&self, cx: &mut Context<Self>) -> AnyElement {
        let shared = self.page().thread_id().and_then(|thread_id| crate::model_chip(thread_id, cx));
        shared.unwrap_or_else(|| self.render_account_picker(cx))
    }

    /// Home: the account, grouped by provider.
    fn render_account_picker(&self, cx: &mut Context<Self>) -> AnyElement {
        let accounts = self.shown.composer.accounts.clone();
        let chosen = accounts.iter().find(|account| account.checked);
        let label = chosen.map(|account| account.name.clone()).unwrap_or_else(|| "Default account".into());
        let logo = chosen.map(|account| provider_logo(&account.provider, px(15.), cx)).unwrap_or_else(|| chip_icon("bot", cx));
        let view = cx.entity();
        let menu = chip("mmwm-account", logo, label, look::ink(cx)).tooltip("The account the new thread starts on").dropdown_menu_with_anchor(Anchor::BottomLeft, move |mut menu, _, _| {
            let mut last_provider = "";
            for account in &accounts {
                if account.provider != last_provider {
                    menu = menu.label(provider_title(&account.provider));
                    last_provider = &account.provider;
                }
                let (view, agent_id) = (view.clone(), account.id.clone());
                let name = if account.ready { account.name.clone() } else { format!("{}  at limit", account.name) };
                menu = menu.item(PopupMenuItem::new(name).checked(account.checked).on_click(move |_, _, cx| view.update(cx, |this, cx| this.pick_home_account(agent_id.clone(), cx))));
            }
            ui::picker_menu(menu)
        });
        menu.into_any_element()
    }

    fn pick_home_account(&mut self, agent_id: String, cx: &mut Context<Self>) {
        play(Sound::Select);
        self.home_agent = Some(agent_id);
        self.refresh_from_hub(cx);
        cx.notify();
    }

    /// Home only: where the new thread works. A worktree is made only when you pick it.
    pub(super) fn render_place_picker(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.page().thread_id().is_some() {
            return None;
        }
        let own = self.home_worktree;
        let (icon, label) = if own { ("branch", "New worktree") } else { ("folder", "This folder") };
        let view = cx.entity();
        let menu = chip("mmwm-place", chip_icon(icon, cx), label, look::muted(cx)).tooltip("Where the new thread works").dropdown_menu_with_anchor(Anchor::BottomLeft, move |menu, _, _| {
            let choice = |label: &'static str, worktree: bool| {
                let view = view.clone();
                PopupMenuItem::new(label).checked(own == worktree).on_click(move |_, _, cx| {
                    view.update(cx, |this, cx| {
                        play(Sound::Toggle);
                        this.home_worktree = worktree;
                        cx.notify();
                    })
                })
            };
            ui::picker_menu(menu.item(choice("This folder", false)).item(choice("New worktree, with its own branch and folder", true)))
        });
        Some(menu.into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::provider_title;

    #[::core::prelude::v1::test]
    fn headings_start_with_a_capital() {
        assert_eq!(provider_title("codex"), "Codex");
        assert_eq!(provider_title(""), "");
    }
}
