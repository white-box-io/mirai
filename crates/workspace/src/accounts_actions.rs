//! What the Accounts pages do: hide, remove, start/stop, log in, add, share SSH keys.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, WindowExt as _, h_flex};
use gpui_kit::*;
use hub::HubCall;
use serde_json::Value;

use crate::MiraiWindow;

impl MiraiWindow {
    pub(crate) fn set_account_hidden(&mut self, agent_id: &str, hidden: bool) {
        let hub = self.hub.clone();
        let agent_id = agent_id.to_string();
        tokio::spawn(async move {
            let answer = hub.call(HubCall::SetAgentHidden { agent_id: agent_id.clone(), hidden }).await;
            if let Ok(answer) = answer
                && let Some(error) = answer.get("error").and_then(Value::as_str)
            {
                hub.read().notice.replace(format!("{agent_id}: {error}"));
            }
        });
    }

    pub(crate) fn confirm_remove_account(&mut self, agent_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let agent_id = agent_id.to_string();
        let view = cx.entity();
        agent::sounds::play(agent::sounds::Sound::DialogOpen);
        window.open_dialog(cx, move |dialog, _, cx| {
            let theme = cx.theme().clone();
            let id_for_remove = agent_id.clone();
            let view = view.clone();
            dialog
                .title("Remove account?")
                .child(div().text_sm().text_color(theme.muted_foreground).child(format!("Remove '{agent_id}' from Mirai? Its login files stay on disk, so adding it again reuses them.")))
                .footer(
                    h_flex()
                        .gap_2()
                        .justify_end()
                        .child(Button::new("cancel-remove-account").outline().label("Cancel").on_click(|_, window, cx| window.close_dialog(cx)))
                        .child(Button::new("confirm-remove-account").danger().label("Remove").on_click(move |_, window, cx| {
                            window.close_dialog(cx);
                            agent::sounds::play(agent::sounds::Sound::Deleted);
                            view.update(cx, |this, cx| {
                                this.accounts_ui.selected = None;
                                this.remove_account(&id_for_remove);
                                cx.notify();
                            });
                        })),
                )
        });
    }

    fn remove_account(&mut self, agent_id: &str) {
        let hub = self.hub.clone();
        let agent_id = agent_id.to_string();
        tokio::spawn(async move {
            let answer = hub.call(HubCall::RemoveAgent { agent_id: agent_id.clone() }).await;
            if let Ok(answer) = answer
                && let Some(error) = answer.get("error").and_then(Value::as_str)
            {
                hub.read().notice.replace(format!("{agent_id}: {error}"));
            }
        });
    }

    pub(crate) fn toggle_account_running(&mut self, agent_id: String, running: bool) {
        let hub = self.hub.clone();
        let tool = if running { "agent_stop" } else { "agent_activate" };
        // Starting an agent waits on tokio timers, so it runs on the runtime main() entered, not on GPUI's executor.
        tokio::spawn(async move {
            let answer = crate::settings_view::mirai_tool(&hub, tool, serde_json::json!({ "agent_id": agent_id })).await;
            if let Some(error) = answer.get("error").and_then(Value::as_str) {
                hub.read().notice.replace(format!("{agent_id}: {error}"));
            }
        });
    }

    pub(crate) fn share_ssh_with_antigravity(&mut self, cx: &mut Context<Self>) {
        self.hub.read().notice.replace("SSH for Antigravity: approve the admin prompt…".into());
        let hub = self.hub.clone();
        let work = cx.background_executor().spawn(async move { crate::agy_ssh::share_with_antigravity_accounts() });
        cx.spawn(async move |_, _| {
            let notice = match work.await {
                Ok(summary) => format!("SSH for Antigravity: {summary}"),
                Err(error) => format!("SSH for Antigravity failed: {error:#}"),
            };
            hub.read().notice.replace(notice);
        })
        .detach();
    }

    pub(crate) fn open_account_login(&mut self, agent_id: &str, cx: &mut App) {
        let notice = match agent::accounts::login_for(agent_id) {
            Ok(account) => self.launch_login(&account, cx, "then press Restart"),
            Err(error) => format!("{agent_id} login failed: {error:#}"),
        };
        self.hub.read().notice.replace(notice);
    }

    pub(crate) fn add_account(&mut self, provider: &str, email: &str, cx: &mut App) {
        let notice = match agent::accounts::add_account(provider, email) {
            Ok(account) => format!("{} added · {}", account.id, self.launch_login(&account, cx, "Mirai picks it up")),
            Err(error) => format!("could not add account: {error}"),
        };
        self.hub.read().notice.replace(notice);
    }

    /// Opens the login the chosen way, or copies its command; returns the notice text.
    fn launch_login(&self, account: &agent::accounts::NewAccount, cx: &mut App, after: &str) -> String {
        let method = self.accounts_ui.login_method;
        if let Some(command) = agent::login_launch::command_to_copy(account, method) {
            cx.write_to_clipboard(ClipboardItem::new_string(command));
            return format!("{} copied · paste it in a terminal, log in, {after}", method.label());
        }
        match agent::accounts::open_login(account, method) {
            Ok(()) => format!("log in in the new {} window, {after}", method.label()),
            Err(error) => format!("login failed: {error:#}"),
        }
    }
}
