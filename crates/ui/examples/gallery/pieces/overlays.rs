//! Things that open above the page: dialog, sheet, toast, popover, tooltip, command palette.
//! Each box shows a button that opens the real one, the same call Mirai makes.

use super::row;
use crate::catalog::{Piece, Shared};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::command::{Command, CommandItem, CommandState};
use gpui_kit::component::dialog::{DialogAction, DialogClose, DialogFooter};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::popover::Popover;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, WindowExt as _, v_flex};
use gpui_kit::*;

const GROUP: &str = "Overlays";

pub fn pieces() -> Vec<Piece> {
    vec![
        Piece::new("Dialog", GROUP, "window.open_dialog: title, text, Cancel + action.", dialog).search_words("modal confirm"),
        Piece::new("Sheet", GROUP, "window.open_sheet: right drawer, like Add account.", sheet).search_words("drawer side panel"),
        Piece::new("Toast", GROUP, "window.push_notification: info, success, warning, error.", toasts).search_words("notification alert"),
        Piece::new("Popover", GROUP, "Popover: click a trigger, a card opens under it.", popover).search_words("popup card"),
        Piece::new("Tooltip", GROUP, "Tooltip on hover, text only and with a key.", tooltips).search_words("hover hint"),
        Piece::new("Command palette", GROUP, "Command in a dialog: search a list, Enter picks.", command_palette).search_words("finder search palette"),
    ]
}

fn dialog(_: &Shared, _: &mut Window, _: &mut App) -> AnyElement {
    Button::new("open-dialog")
        .outline()
        .label("Open dialog")
        .on_click(|_, window, cx| {
            window.open_dialog(cx, |dialog, _, _| {
                let footer = DialogFooter::new()
                    .child(DialogClose::new().child(Button::new("dialog-cancel").outline().label("Cancel")))
                    .child(DialogAction::new().child(Button::new("dialog-delete").danger().label("Delete thread")));
                dialog.title("Delete thread").child("The chat and its notes go away. This cannot be undone.").footer(footer)
            });
        })
        .into_any_element()
}

fn sheet(_: &Shared, _: &mut Window, _: &mut App) -> AnyElement {
    Button::new("open-sheet")
        .outline()
        .label("Open sheet")
        .on_click(|_, window, cx| {
            window.open_sheet(cx, |sheet, _, _| {
                let footer = row().child(Button::new("sheet-cancel").outline().label("Cancel")).child(Button::new("sheet-save").primary().label("Save"));
                sheet.size(px(560.)).title("Add account").child("Sheet body goes here.").footer(footer)
            });
        })
        .into_any_element()
}

fn toasts(_: &Shared, _: &mut Window, _: &mut App) -> AnyElement {
    let toast_button = |id: &'static str, label: &'static str, make: fn() -> Notification| {
        Button::new(id).outline().small().label(label).on_click(move |_, window, cx| window.push_notification(make(), cx))
    };
    row()
        .child(toast_button("toast-info", "Info", || Notification::info("Pulled 4 tables.")))
        .child(toast_button("toast-success", "Success", || Notification::success("Account signed in.")))
        .child(toast_button("toast-warning", "Warning", || Notification::warning("Quota at 90%.")))
        .child(toast_button("toast-error", "Error", || Notification::error("Build failed.")))
        .into_any_element()
}

fn popover(_: &Shared, _: &mut Window, _: &mut App) -> AnyElement {
    let trigger = Button::new("popover-trigger").outline().label("Context: 42%");
    Popover::new("gallery-popover")
        .trigger(trigger)
        .content(|_, _, cx| {
            let muted = cx.theme().muted_foreground;
            v_flex()
                .w(px(240.))
                .gap_1()
                .child(div().text_sm().font_weight(FontWeight::MEDIUM).child("Context window"))
                .child(div().text_xs().text_color(muted).child("84k of 200k tokens used. Compact when it gets near full."))
        })
        .into_any_element()
}

fn tooltips(_: &Shared, _: &mut Window, _: &mut App) -> AnyElement {
    row()
        .child(Button::new("tooltip-plain").outline().label("Hover me").tooltip("Copy to clipboard"))
        .child(Button::new("tooltip-key").outline().icon(ui::mirai_icon("plus")).tooltip_with_action("New thread", &NewThreadSample, None))
        .child(div().id("tooltip-text").text_sm().child("Plain text").tooltip(|window, cx| Tooltip::new("Tooltip on any element").build(window, cx)))
        .into_any_element()
}

actions!(gallery, [NewThreadSample]);

fn command_palette(_: &Shared, _: &mut Window, _: &mut App) -> AnyElement {
    Button::new("open-command")
        .outline()
        .label("Open palette")
        .on_click(|_, window, cx| {
            let palette = cx.new(|cx| CommandState::new(window, cx));
            window.open_dialog(cx, move |dialog, _, _| {
                let palette = palette.clone();
                dialog.close_button(false).p_0().content(move |content, _, cx| {
                    let names = ["Open file", "New thread", "Switch theme", "Pull tables", "Open settings"];
                    let items = names.into_iter().map(|name| CommandItem::new().label(name));
                    content.child(
                        Command::new(&palette)
                            .bordered(false)
                            .rounded(cx.theme().radius_lg)
                            .placeholder("Type a command…")
                            .max_h(px(320.))
                            .items(items)
                            .on_confirm(|_, window, cx| window.close_dialog(cx)),
                    )
                })
            });
        })
        .into_any_element()
}
