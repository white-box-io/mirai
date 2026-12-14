//! The right-click menu of a browser tab.

use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::*;

use crate::MiraiWindow;
use crate::browser::agent_tabs::tab_label;

pub(super) struct TabMenuState {
    pub id: u32,
    pub pinned: bool,
    pub muted: bool,
    pub is_last: bool,
    pub is_only: bool,
}

pub(super) fn browser_tab_menu(popup: PopupMenu, view: &Entity<MiraiWindow>, state: &TabMenuState) -> PopupMenu {
    let id = state.id;
    let (reload, duplicate, pin, mute, close, others, right) = (view.clone(), view.clone(), view.clone(), view.clone(), view.clone(), view.clone(), view.clone());
    popup
        .item(PopupMenuItem::new("Reload").on_click(move |_, _, cx| reload.update(cx, |this, _| this.reload_browser_tab(id))))
        .item(PopupMenuItem::new("Duplicate").on_click(move |_, window, cx| duplicate.update(cx, |this, cx| this.duplicate_browser_tab(id, window, cx))))
        .item(PopupMenuItem::new(if state.pinned { "Unpin tab" } else { "Pin tab" }).on_click(move |_, _, cx| pin.update(cx, |this, cx| this.toggle_browser_tab_pin(id, cx))))
        .item(PopupMenuItem::new(if state.muted { "Unmute tab" } else { "Mute tab" }).on_click(move |_, _, cx| mute.update(cx, |this, cx| this.browser_toggle_mute(id, cx))))
        .item(PopupMenuItem::new("Copy tab id").on_click(move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(tab_label(id)))))
        .separator()
        .item(PopupMenuItem::new("Close").on_click(move |_, _, cx| close.update(cx, |this, cx| this.close_browser_tab(id, cx))))
        .item(PopupMenuItem::new("Close other tabs").disabled(state.is_only).on_click(move |_, _, cx| others.update(cx, |this, cx| this.close_other_browser_tabs(id, cx))))
        .item(PopupMenuItem::new("Close tabs to the right").disabled(state.is_last).on_click(move |_, _, cx| right.update(cx, |this, cx| this.close_browser_tabs_to_right(id, cx))))
}
