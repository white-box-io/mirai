//! The account editor's setting cards: Identity, Running, Sign-in and Remove.

use gpui_kit::component::button::Button;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Disableable as _, h_flex};
use gpui_kit::*;
use hub::HubCall;
use ui::kit::settings::{settings_card, settings_row, settings_section};

use crate::MiraiWindow;
use crate::accounts_view::AccountRow;
use crate::settings_kit::CONTROL_HEIGHT;

const ACCENTS: [(&str, &str); 8] = [("Ember", "#E8722F"), ("Amber", "#D9A441"), ("Leaf", "#4CAF6A"), ("Teal", "#2BB5A6"), ("Sky", "#3B82F6"), ("Violet", "#7C5CE0"), ("Rose", "#D9549C"), ("Red", "#E5484D")];

fn color_of(hex: &str) -> Hsla {
    u32::from_str_radix(hex.trim_start_matches('#'), 16).map(|value| rgb(value).into()).unwrap_or(black())
}

fn accent_name(hex: Option<&str>) -> &'static str {
    let Some(hex) = hex else { return "None" };
    ACCENTS.iter().find(|(_, value)| value.eq_ignore_ascii_case(hex)).map(|(name, _)| *name).unwrap_or("Custom")
}

fn accent_chip(color: Option<Hsla>, cx: &App) -> Div {
    let theme = cx.theme();
    match color {
        Some(color) => div().size(px(10.)).flex_none().rounded_full().bg(color),
        None => div().size(px(10.)).flex_none().rounded_full().border_1().border_color(theme.muted_foreground.opacity(0.6)),
    }
}

fn section_card(rows: Vec<AnyElement>, cx: &App) -> Div {
    settings_card(rows, cx)
}

impl MiraiWindow {
    pub(crate) fn render_identity_section(&self, row: &AccountRow, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (title, _) = row.title_and_identity();
        let name = div().max_w(px(240.)).truncate().text_size(ui::kit::tokens::text_ui(cx)).child(title);
        let default_id = row.id.clone();
        let is_default = row.is_default;
        let default_switch = Switch::new("account-default").checked(is_default).disabled(is_default).on_click(cx.listener(move |this, _, _, _| {
            if !is_default {
                agent::sounds::play(agent::sounds::Sound::Toggle);
                this.hub.send(HubCall::SetDefaultAgent { agent_id: default_id.clone() });
            }
        }));
        let rows = vec![
            settings_row("Name", "Shown in pickers and thread headers.", name, cx).into_any_element(),
            settings_row("Colour", "Tints its name in lists.", self.render_accent_menu(&row.id, cx), cx).into_any_element(),
            settings_row("Default account", if is_default { "New threads start here." } else { "New threads start here unless you pick another." }, default_switch, cx).into_any_element(),
        ];
        settings_section("Identity", "How it shows in Mirai.", section_card(rows, cx), cx)
    }

    fn render_accent_menu(&self, agent_id: &str, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let current = agent::store::load_preferences().account_accents.get(agent_id).cloned();
        let label = accent_name(current.as_deref());
        let chip = accent_chip(current.as_deref().map(color_of), cx);
        let view = cx.entity();
        let agent_id = agent_id.to_string();
        let menu = Button::new("account-accent").outline().h(CONTROL_HEIGHT).label(label).dropdown_caret(true).dropdown_menu(move |menu, _, _| {
            let mut menu = ui::picker_menu(menu);
            let choices: Vec<(&'static str, Option<&'static str>)> = std::iter::once(("None", None)).chain(ACCENTS.iter().map(|(name, hex)| (*name, Some(*hex)))).collect();
            for (name, hex) in choices {
                let view = view.clone();
                let agent_id = agent_id.clone();
                menu = menu.item(PopupMenuItem::new(name).on_click(move |_, _, cx| view.update(cx, |this, cx| this.set_account_accent(&agent_id, hex, cx))));
            }
            menu
        });
        h_flex().gap_2().items_center().child(chip).child(menu)
    }

    fn set_account_accent(&mut self, agent_id: &str, hex: Option<&str>, cx: &mut Context<Self>) {
        let mut preferences = agent::store::load_preferences();
        match hex {
            Some(hex) => preferences.account_accents.insert(agent_id.to_string(), hex.to_string()),
            None => preferences.account_accents.remove(agent_id),
        };
        agent::store::save_preferences(&preferences);
        cx.notify();
    }

    pub(crate) fn render_running_section(&self, row: &AccountRow, keeps_warm: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let hidden = row.hidden;
        let (enable_id, warm_id) = (row.id.clone(), row.id.clone());
        let on_switch = Switch::new("account-detail-on").checked(!hidden).on_click(cx.listener(move |this, _, _, cx| {
            agent::sounds::play(agent::sounds::Sound::Toggle);
            this.set_account_hidden(&enable_id, !hidden);
            cx.notify();
        }));
        let warm_switch = Switch::new("account-detail-warm").checked(keeps_warm).on_click(cx.listener(move |this, _, _, cx| {
            agent::sounds::play(agent::sounds::Sound::Toggle);
            this.hub.send(HubCall::SetKeepWarm { agent_id: warm_id.clone(), on: !keeps_warm });
            cx.notify();
        }));
        let rows = vec![
            settings_row("On", "Off keeps it out of every picker and task.", on_switch, cx).into_any_element(),
            settings_row("Keep warm", "Stays started so tasks begin at once; uses more memory.", warm_switch, cx).into_any_element(),
        ];
        settings_section("Running", "When it wakes and sleeps.", section_card(rows, cx), cx)
    }

    pub(crate) fn render_sign_in_section(&self, row: &AccountRow, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (_, identity) = row.title_and_identity();
        let signed_in_as = if identity.is_empty() { row.id.clone() } else { identity };
        let has_login = agent::accounts::has_login(&row.id);
        let control = if has_login {
            let login_id = row.id.clone();
            Button::new("account-login").outline().h(CONTROL_HEIGHT).label("Log in again").on_click(cx.listener(move |this, _, _, cx| this.open_account_login(&login_id, cx))).into_any_element()
        } else {
            div().into_any_element()
        };
        let mut rows = vec![settings_row("Signed in as", signed_in_as, control, cx).into_any_element()];
        if has_login {
            let view = cx.entity();
            rows.push(crate::accounts_sign_in_methods::method_picker(&view, self.accounts_ui.login_method, cx).into_any_element());
        }
        settings_section("Sign-in", "The login behind it.", section_card(rows, cx), cx)
    }

    pub(crate) fn render_remove_section(&self, row: &AccountRow, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let hidden = row.hidden;
        let (hide_id, remove_id) = (row.id.clone(), row.id.clone());
        let hide = Button::new("account-hide").outline().h(CONTROL_HEIGHT).label(if hidden { "Show" } else { "Hide" }).on_click(cx.listener(move |this, _, _, cx| {
            this.set_account_hidden(&hide_id, !hidden);
            cx.notify();
        }));
        let remove = Button::new("account-remove").outline().h(CONTROL_HEIGHT).text_color(cx.theme().danger).label("Remove").on_click(cx.listener(move |this, _, window, cx| this.confirm_remove_account(&remove_id, window, cx)));
        let rows = vec![
            settings_row(if hidden { "Show" } else { "Hide" }, if hidden { "Show it to use it again." } else { "Hidden accounts never start." }, hide, cx).into_any_element(),
            settings_row("Remove account", "Takes it out of Mirai.", remove, cx).into_any_element(),
        ];
        settings_section("Remove", "Your login files stay on disk.", section_card(rows, cx), cx)
    }
}
