//! "Add account": pick a provider from a grid of tiles joined by thin lines, type the email, then Sign in
//! opens the provider's login in a terminal tab.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{ActiveTheme as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::MiraiWindow;
use ui::kit::accounts::{mono, spread_row, two_tone};
use crate::accounts_view::provider_label;
use crate::settings_kit::CONTROL_HEIGHT;

const TILES_PER_ROW: usize = 3;
const DRAWER_WIDTH: f32 = 560.;
const BAND_HEIGHT: f32 = 190.;

fn provider_command(provider: &str) -> &'static str {
    match provider {
        "codex" => "codex login",
        "opencode" => "opencode auth",
        "mirai-opencode" => "our harness",
        "kiro" => "kiro-cli login",
        "qoder" => "qodercli login",
        "agy" => "agy CLI · own user",
        "freebuff" => "freebuff login",
        _ => "",
    }
}

impl MiraiWindow {
    pub(crate) fn open_add_account(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        agent::sounds::play(agent::sounds::Sound::DialogOpen);
        self.accounts_ui.add_provider = agent::accounts::ADDABLE_PROVIDERS.first().copied();
        let email = cx.new(|cx| InputState::new(window, cx).placeholder("name@example.com"));
        let view = cx.entity();
        window.open_sheet(cx, move |sheet, _, cx| {
            let chosen = view.read(cx).accounts_ui.add_provider;
            let method = view.read(cx).accounts_ui.login_method;
            let install = chosen.and_then(|provider| crate::accounts_sign_in_methods::install_row(provider, cx));
            let body = v_flex()
                .w_full()
                .child(header_band(cx))
                .child(provider_grid(&view, chosen, cx))
                .child(
                    v_flex()
                        .px(px(24.))
                        .py(px(18.))
                        .gap(px(6.))
                        .child(div().text_size(ui::kit::tokens::text_ui(cx)).font_weight(FontWeight::MEDIUM).child("Email"))
                        .child(Input::new(&email).h(CONTROL_HEIGHT))
                        .child(crate::accounts_sign_in_methods::method_picker(&view, method, cx))
                        .children(install)
                        .child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(cx.theme().muted_foreground).child("Mirai picks up the new account by itself.")),
                );
            let email = email.clone();
            let view = view.clone();
            sheet.size(px(DRAWER_WIDTH)).resizable(false).p_0().title(mono("esc to close", cx.theme().muted_foreground, cx)).child(body).footer(
                spread_row()
                    .w_full()
                    .px(px(8.))
                    .child(div().flex_1())
                    .child(Button::new("add-account-cancel").outline().h(CONTROL_HEIGHT).label("Cancel").on_click(|_, window, cx| window.close_sheet(cx)))
                    .child(Button::new("add-account-sign-in").primary().h(CONTROL_HEIGHT).label("Sign in").icon(ui::mirai_icon("chevron-right")).on_click(move |_, window, cx| {
                        let typed = email.read(cx).value().trim().to_string();
                        if !typed.contains('@') {
                            window.push_notification("Type the account's email first.", cx);
                            return;
                        }
                        let Some(provider) = view.read(cx).accounts_ui.add_provider else { return };
                        agent::sounds::play(agent::sounds::Sound::Confirm);
                        view.update(cx, |this, cx| this.add_account(provider, &typed, cx));
                        window.close_sheet(cx);
                    })),
            )
        });
    }
}

fn header_band(cx: &App) -> Div {
    let theme = cx.theme();
    div()
        .relative()
        .w_full()
        .h(px(BAND_HEIGHT))
        .overflow_hidden()
        .border_t_1()
        .border_color(::theme::palette(cx).line)
        .child(chat_transcript::empty_chat_backdrop::band_backdrop(DRAWER_WIDTH, cx))
        .child(
            v_flex()
                .absolute()
                .left_0()
                .right_0()
                .bottom_0()
                .px(px(24.))
                .py(px(16.))
                .bg(theme.background.opacity(0.75))
                .child(two_tone("Add account.", "Pick the provider to sign in with.", px(20.), cx)),
        )
}

fn provider_grid(view: &Entity<MiraiWindow>, chosen: Option<&'static str>, cx: &App) -> Div {
    let line = ::theme::palette(cx).line;
    let mut grid = v_flex().w_full().border_t_1().border_b_1().border_color(line);
    for (row_number, providers) in agent::accounts::ADDABLE_PROVIDERS.chunks(TILES_PER_ROW).enumerate() {
        let mut row = h_flex().w_full().items_stretch().when(row_number > 0, |row| row.border_t_1().border_color(line));
        for slot in 0..TILES_PER_ROW {
            let tile = match providers.get(slot) {
                Some(provider) => provider_tile(view, provider, chosen == Some(*provider), cx).into_any_element(),
                None => div().flex_1().into_any_element(),
            };
            row = row.child(div().flex_1().min_w_0().when(slot > 0, |cell| cell.border_l_1().border_color(line)).child(tile));
        }
        grid = grid.child(row);
    }
    grid
}

fn provider_tile(view: &Entity<MiraiWindow>, provider: &'static str, chosen: bool, cx: &App) -> Stateful<Div> {
    let theme = cx.theme();
    let view = view.clone();
    ui::kit::tiles::drawer_tile(SharedString::from(format!("add-provider-{provider}")), chosen, cx)
        .child(ui::brand_icon(provider, px(22.), theme))
        .child(
            v_flex()
                .gap(px(3.))
                .child(div().truncate().text_size(ui::kit::tokens::text_ui(cx)).font_weight(FontWeight::MEDIUM).child(provider_label(provider).to_string()))
                .child(mono(provider_command(provider), theme.muted_foreground, cx).truncate()),
        )
        .on_click(move |_, _, cx| {
            agent::sounds::play(agent::sounds::Sound::Select);
            view.update(cx, |this, cx| {
                this.accounts_ui.add_provider = Some(provider);
                cx.notify();
            });
        })
}
