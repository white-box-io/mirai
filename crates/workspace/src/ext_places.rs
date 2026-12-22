//! Where each extension view container shows, like VS Code's "Move View": the left side bar, the right panel
//! (beside the chat, with a tab back to it) or the bottom panel (beside the terminals). The choice is kept per
//! container id in `~/.mirai/extension-view-places.json`.
//!
//! On the right, each container opens as a tab next to the chat tabs, so several (Claude Code, Antigravity, ...)
//! stay open at once: `dock_ext_tabs` holds the open ones in order, `dock_ext` the one showing (None = the chat).

use std::collections::HashMap;
use std::path::PathBuf;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex};
use gpui_kit::*;
use serde::{Deserialize, Serialize};

use ui::kit::shell::tabs::{tab_label, thread_tab_close_slot};

use crate::MiraiWindow;
use crate::layout_regions::{BottomTab, SideView};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ExtPlace {
    #[default]
    Left,
    Right,
    Bottom,
}

impl ExtPlace {
    pub(crate) fn label(self) -> &'static str {
        match self {
            ExtPlace::Left => "Move to Left Side Bar",
            ExtPlace::Right => "Move to Right Panel",
            ExtPlace::Bottom => "Move to Bottom Panel",
        }
    }
}

fn places_file() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    Some(PathBuf::from(home).join(".mirai").join("extension-view-places.json"))
}

pub(crate) fn load_places() -> HashMap<String, ExtPlace> {
    places_file().and_then(|file| std::fs::read_to_string(file).ok()).and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

fn save_places(places: &HashMap<String, ExtPlace>) {
    let Some(file) = places_file() else { return };
    if let Some(folder) = file.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
    if let Ok(text) = serde_json::to_string_pretty(places) {
        let _ = std::fs::write(file, text);
    }
}

impl MiraiWindow {
    fn container_id(&self, index: u16, cx: &App) -> Option<String> {
        self.ext_host.read(cx).contributions.containers.get(index as usize).map(|container| container.id.clone())
    }

    pub(crate) fn ext_place(&self, index: u16, cx: &App) -> ExtPlace {
        self.container_id(index, cx).and_then(|id| self.ext_places.get(&id).copied()).unwrap_or_default()
    }

    /// Whether container `index` shows now, wherever it lives.
    pub(crate) fn ext_container_shown(&self, index: u16, cx: &App) -> bool {
        match self.ext_place(index, cx) {
            ExtPlace::Left => self.side_view_shown(SideView::Extension(index)),
            ExtPlace::Right => self.chat_open && self.dock_ext == Some(index),
            ExtPlace::Bottom => self.bottom_open && self.bottom_tab == BottomTab::Extension(index),
        }
    }

    /// The activity bar button: shows the container in its place, or hides it when it already shows.
    pub(crate) fn toggle_ext_container(&mut self, index: u16, cx: &mut Context<Self>) {
        if !self.ext_container_shown(index, cx) {
            self.reveal_ext_container(index, cx);
            return;
        }
        match self.ext_place(index, cx) {
            ExtPlace::Left => self.toggle_side_view(SideView::Extension(index), cx),
            ExtPlace::Right => {
                self.dock_ext = None;
                self.chat_open = false;
                self.save_layout_now();
            }
            ExtPlace::Bottom => {
                self.bottom_open = false;
                self.bottom_tab = BottomTab::Terminal;
                self.save_layout_now();
            }
        }
        cx.notify();
    }

    /// Shows container `index` in its place and leaves it open.
    pub(crate) fn reveal_ext_container(&mut self, index: u16, cx: &mut Context<Self>) {
        match self.ext_place(index, cx) {
            ExtPlace::Left => self.show_side_view(SideView::Extension(index), cx),
            ExtPlace::Right => {
                if !self.dock_ext_tabs.contains(&index) {
                    self.dock_ext_tabs.push(index);
                }
                self.dock_ext = Some(index);
                self.chat_open = true;
                self.save_layout_now();
            }
            ExtPlace::Bottom => {
                self.bottom_tab = BottomTab::Extension(index);
                self.bottom_open = true;
                self.save_layout_now();
            }
        }
        cx.notify();
    }

    /// Moves container `index` to `place`, takes it out of where it was, and shows it there.
    pub(crate) fn move_ext_container(&mut self, index: u16, place: ExtPlace, cx: &mut Context<Self>) {
        let Some(id) = self.container_id(index, cx) else { return };
        if self.side_view == SideView::Extension(index) {
            self.side_view = SideView::Threads;
            self.show_sidebar = false;
        }
        if self.dock_ext == Some(index) {
            self.dock_ext = None;
        }
        self.dock_ext_tabs.retain(|&open| open != index);
        if self.bottom_tab == BottomTab::Extension(index) {
            self.bottom_tab = BottomTab::Terminal;
        }
        if place == ExtPlace::Left {
            self.ext_places.remove(&id);
        } else {
            self.ext_places.insert(id, place);
        }
        save_places(&self.ext_places);
        self.reveal_ext_container(index, cx);
    }

    /// The webview views to show this frame: those of the containers in sight in each place.
    pub(crate) fn ext_views_in_sight(&self, cx: &App) -> Vec<u16> {
        let panels = self.visible_panels();
        let mut shown = Vec::new();
        if panels.contains(&crate::PanelKind::Sidebar)
            && let SideView::Extension(index) = self.side_view
            && self.ext_place(index, cx) == ExtPlace::Left
        {
            shown.push(index);
        }
        if panels.contains(&crate::PanelKind::Dock)
            && let Some(index) = self.dock_ext
        {
            shown.push(index);
        }
        if self.bottom_open
            && let BottomTab::Extension(index) = self.bottom_tab
        {
            shown.push(index);
        }
        shown
    }

    /// The `⋯` button of a container's header: move it to another place.
    pub(crate) fn ext_place_menu(&self, index: u16, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let current = self.ext_place(index, cx);
        let view = cx.entity();
        Button::new(ElementId::Name(format!("ext-place-{index}").into()))
            .ghost()
            .with_size(px(22.))
            .icon(ui::mirai_icon("more").text_color(cx.theme().muted_foreground))
            .tooltip("Move view")
            .dropdown_menu(move |menu: PopupMenu, _, _| {
                let mut menu = menu;
                for place in [ExtPlace::Left, ExtPlace::Right, ExtPlace::Bottom] {
                    let view = view.clone();
                    menu = menu.item(PopupMenuItem::new(place.label()).checked(place == current).on_click(move |_, _, cx| view.update(cx, |this, cx| this.move_ext_container(index, place, cx))));
                }
                ui::picker_menu(menu)
            })
    }

    /// The containers open as tabs in the right panel that can show now: still contributed, still on the right.
    pub(crate) fn open_dock_ext_tabs(&self, cx: &App) -> Vec<(u16, String, Option<PathBuf>)> {
        let host = self.ext_host.read(cx);
        let visible = host.visible_containers();
        self.dock_ext_tabs
            .iter()
            .filter(|&&index| visible.contains(&(index as usize)) && self.ext_place(index, cx) == ExtPlace::Right)
            .filter_map(|&index| host.contributions.containers.get(index as usize).map(|container| (index, container.title.clone(), container.icon.clone())))
            .collect()
    }

    /// Shows the open container tab `index` in the right panel.
    pub(crate) fn select_dock_ext(&mut self, index: u16, cx: &mut Context<Self>) {
        self.dock_ext = Some(index);
        self.chat_open = true;
        cx.notify();
    }

    /// Closes the container tab `index`. When it was showing, the tab after it shows, else the one before,
    /// else the chat. The extension keeps running, so opening it again finds it as it was.
    pub(crate) fn close_dock_ext_tab(&mut self, index: u16, cx: &mut Context<Self>) {
        let Some(position) = self.dock_ext_tabs.iter().position(|&open| open == index) else { return };
        self.dock_ext_tabs.remove(position);
        if self.dock_ext == Some(index) {
            let shown: Vec<u16> = self.open_dock_ext_tabs(cx).into_iter().map(|(open, _, _)| open).collect();
            let after = self.dock_ext_tabs[position..].iter().find(|open| shown.contains(open));
            let before = self.dock_ext_tabs[..position].iter().rev().find(|open| shown.contains(open));
            self.dock_ext = after.or(before).copied();
        }
        cx.notify();
    }

    /// The open container tabs, drawn like the thread tabs beside them: the extension's icon, its title, an x.
    pub(crate) fn render_dock_ext_tabs(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let chat_shows = self.dock_ext.is_none();
        self.open_dock_ext_tabs(cx)
            .into_iter()
            .map(|(index, title, icon)| {
                let active = !chat_shows && self.dock_ext == Some(index);
                let group = SharedString::from(format!("dock-ext-tab-{index}"));
                let color = if active { theme.foreground } else { theme.muted_foreground };
                let icon = crate::extension_glue::ext_activity_icon(icon.as_deref(), color, px(14.));
                let view = cx.entity();
                let on_close = Box::new(move |_: &mut Window, cx: &mut App| view.update(cx, |this, cx| this.close_dock_ext_tab(index, cx)));
                let close = thread_tab_close_slot(DOCK_EXT_CLOSE_ID_BASE + index as usize, active, group.clone(), &theme, on_close);
                crate::file_tabs::tab_shell(group.clone(), active, &theme)
                    .group(group)
                    .child(div().flex_none().child(icon))
                    .child(tab_label(title.clone(), false))
                    .child(close)
                    .tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(title.clone()).build(window, cx))
                    .on_click(cx.listener(move |this, _, _, cx| this.select_dock_ext(index, cx)))
                    .on_mouse_up(MouseButton::Middle, cx.listener(move |this, _, _, cx| this.close_dock_ext_tab(index, cx)))
                    .into_any_element()
            })
            .collect()
    }

    /// A "Chat" tab for when the right panel has extension tabs but no thread tabs, so there is a way back.
    pub(crate) fn render_dock_chat_tab(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        crate::file_tabs::tab_shell(SharedString::from("dock-chat-tab"), self.dock_ext.is_none(), &theme)
            .child(tab_label("Chat", false))
            .on_click(cx.listener(|this, _, _, cx| {
                this.dock_ext = None;
                this.chat_open = true;
                cx.notify();
            }))
            .into_any_element()
    }

    /// The right panel while one of its container tabs shows: the same tab row as the chat (threads, then
    /// extensions), the move menu at the end, then the container's views.
    pub(crate) fn render_dock_ext(&mut self, index: u16, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let strip = h_flex()
            .h(px(32.))
            .flex_none()
            .pr_1()
            .gap_1()
            .items_center()
            .text_size(px(13.))
            .border_b_1()
            .border_color(ui::synara::inset_border(cx))
            .bg(theme.tab_bar)
            .child(self.render_thread_tabs(cx))
            .child(self.ext_place_menu(index, cx));
        let body = self.render_ext_container_body(index, window, cx);
        div().size_full().flex().flex_col().bg(theme.background).child(strip).child(div().flex_1().min_h_0().child(body)).into_any_element()
    }
}

/// Close buttons of container tabs get ids past the thread tabs' so the two never clash in one row.
const DOCK_EXT_CLOSE_ID_BASE: usize = 100_000;
