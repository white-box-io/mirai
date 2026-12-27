//! Small dialogs: ask before a risky command, ask for a new branch name.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dialog::{DialogAction, DialogClose, DialogFooter};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{WindowExt as _, v_flex};
use gpui_kit::*;
use std::rc::Rc;

use crate::GitPanel;

type PanelAction = Rc<dyn Fn(&mut GitPanel, &mut Window, &mut Context<GitPanel>)>;

fn footer(ok_button: Button) -> DialogFooter {
    DialogFooter::new()
        .child(DialogClose::new().child(Button::new("git-dialog-cancel").label("Cancel").ghost().h(px(28.))))
        .child(DialogAction::new().child(ok_button))
}

pub fn confirm_danger(
    panel: &Entity<GitPanel>,
    title: String,
    detail: String,
    ok_label: &'static str,
    action: impl Fn(&mut GitPanel, &mut Window, &mut Context<GitPanel>) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let panel = panel.clone();
    let action: PanelAction = Rc::new(action);
    window.open_dialog(cx, move |dialog, _, cx| {
        let panel = panel.clone();
        let action = action.clone();
        dialog
            .title(title.clone())
            .child(v_flex().gap_2().child(div().text_size(ui::kit::tokens::text_ui(cx)).text_color(::theme::palette(cx).text_soft).child(detail.clone())))
            .footer(footer(Button::new("git-dialog-ok").label(ok_label).danger().h(px(28.))))
            .on_ok(move |_, window, cx| {
                panel.update(cx, |panel, cx| action(panel, window, cx));
                true
            })
    });
}

pub fn ask_branch_name(panel: &Entity<GitPanel>, window: &mut Window, cx: &mut App) {
    let input = cx.new(|cx| InputState::new(window, cx).placeholder("feature/my-change"));
    let panel = panel.clone();
    window.open_dialog(cx, move |dialog, _, _| {
        let input_for_ok = input.clone();
        let panel = panel.clone();
        dialog.title("New branch").child(Input::new(&input).h(px(28.))).footer(footer(Button::new("git-dialog-ok").label("Create branch").primary().h(px(28.)))).on_ok(move |_, window, cx| {
            let name = input_for_ok.read(cx).value().trim().to_string();
            if name.is_empty() {
                return false;
            }
            panel.update(cx, |panel, cx| panel.create_branch(name, window, cx));
            true
        })
    });
}
