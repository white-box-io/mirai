//! "Sign-in method": how a provider login opens (Windows Terminal, Command Prompt, PowerShell)
//! or which command gets copied, plus the install command for npm-based CLIs.

use agent::login_launch::{LOGIN_METHODS, LoginMethod};
use gpui_kit::component::button::Button;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::*;

use crate::MiraiWindow;
use crate::settings_kit::{CONTROL_HEIGHT, segment};
use ui::kit::accounts::mono;

/// The npm install command for providers that ship on npm; any recent version logs in the same way.
pub(crate) fn install_command(provider: &str) -> Option<&'static str> {
    match provider {
        "codex" => Some("npm install -g @openai/codex@latest"),
        "opencode" => Some("npm install -g @opencode/cli@latest"),
        _ => None,
    }
}

pub(crate) fn method_picker(view: &Entity<MiraiWindow>, chosen: LoginMethod, cx: &App) -> Div {
    let theme = cx.theme();
    let mut buttons = h_flex().flex_wrap().gap(px(6.));
    for method in LOGIN_METHODS {
        buttons = buttons.child(method_button(view, method, method == chosen, cx));
    }
    v_flex()
        .gap(px(6.))
        .py(px(10.))
        .child(div().text_size(ui::kit::tokens::text_ui(cx)).font_weight(FontWeight::MEDIUM).child("Sign-in method"))
        .child(buttons)
        .child(mono(chosen.hint(), theme.muted_foreground, cx))
}

fn method_button(view: &Entity<MiraiWindow>, method: LoginMethod, chosen: bool, cx: &App) -> Stateful<Div> {
    let view = view.clone();
    let choice = segment(SharedString::from(format!("login-method-{method:?}")), chosen, cx).h(CONTROL_HEIGHT).child(method.label());
    choice.on_click(move |_, _, cx| {
        agent::sounds::play(agent::sounds::Sound::Select);
        view.update(cx, |this, cx| {
            this.accounts_ui.login_method = method;
            cx.notify();
        });
    })
}

pub(crate) fn install_row(provider: &str, cx: &App) -> Option<Div> {
    let command = install_command(provider)?;
    let theme = cx.theme();
    let copy = Button::new(SharedString::from(format!("copy-install-{provider}")))
        .outline()
        .h(CONTROL_HEIGHT)
        .label("Copy")
        .on_click(move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(command.to_string())));
    Some(
        v_flex()
            .gap(px(4.))
            .child(div().text_size(ui::kit::tokens::text_ui(cx)).font_weight(FontWeight::MEDIUM).child("Install"))
            .child(h_flex().gap(px(8.)).child(mono(command, theme.foreground, cx).flex_1()).child(copy))
            .child(mono("Any version works; Mirai only runs its login command.", theme.muted_foreground, cx)),
    )
}
