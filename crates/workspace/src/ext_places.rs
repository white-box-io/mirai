//! Where each extension view container shows, like VS Code's "Move View": the left side bar, the right panel
//! (beside the chat, with a tab back to it) or the bottom panel (beside the terminals). The choice is kept per
//! container id in `~/.mirai/extension-view-places.json`.

use std::collections::HashMap;
use std::path::PathBuf;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex};
use gpui_kit::*;
use serde::{Deserialize, Serialize};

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

    /// The right panel while a container lives there: a tab back to the chat, the container's tab, its body.
    pub(crate) fn render_dock_ext(&mut self, index: u16, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let title = self.ext_host.read(cx).contributions.containers.get(index as usize).map(|container| container.title.clone()).unwrap_or_default();
        let tab = |id: &'static str, label: String, active: bool| {
            h_flex()
                .id(id)
                .h(px(26.))
                .px_2()
                .items_center()
                .cursor_pointer()
                .rounded_md()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if active { theme.foreground } else { theme.muted_foreground })
                .when(active, |tab| tab.bg(ui::kit::tokens::sidebar_selected(cx)))
                .child(label)
        };
        let strip = h_flex()
            .h(px(32.))
            .px_1()
            .gap_0p5()
            .flex_none()
            .items_center()
            .border_b_1()
            .border_color(theme.border)
            .child(tab("dock-chat-tab", "CHAT".to_string(), false).on_click(cx.listener(|this, _, _, cx| {
                this.dock_ext = None;
                cx.notify();
            })))
            .child(tab("dock-ext-tab", title.to_uppercase(), true))
            .child(div().flex_1())
            .child(self.ext_place_menu(index, cx));
        let body = self.render_ext_container_body(index, window, cx);
        div().size_full().flex().flex_col().bg(theme.background).child(strip).child(div().flex_1().min_h_0().child(body)).into_any_element()
    }
}

use gpui_kit::prelude::FluentBuilder as _;
