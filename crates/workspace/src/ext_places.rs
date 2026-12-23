//! Where each extension view container shows, like VS Code's "Move View": the left side bar, the right panel
//! (beside the chat, with a tab back to it) or the bottom panel (beside the terminals). The choice is kept per
//! container id in `~/.mirai/extension-view-places.json`.
//!
//! On the right, containers open as tabs next to the chat tabs (see `ext_dock_tabs.rs`). The other two places show
//! the shared extension host's one view.

use std::collections::HashMap;
use std::path::PathBuf;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Sizable as _};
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
            ExtPlace::Right => self.chat_open && self.active_dock_container().is_some_and(|id| Some(id) == self.container_id(index, cx).as_deref()),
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
                if let Some(id) = self.container_id(index, cx) {
                    self.show_dock_ext(id, cx);
                }
            }
            ExtPlace::Bottom => {
                self.bottom_tab = BottomTab::Extension(index);
                self.bottom_open = true;
                self.save_layout_now();
            }
        }
        cx.notify();
    }

    /// Moves container `index` to `place` and shows it there. Tabs already open on the right stay until closed: an
    /// agent may be working in them.
    pub(crate) fn move_ext_container(&mut self, index: u16, place: ExtPlace, cx: &mut Context<Self>) {
        let Some(id) = self.container_id(index, cx) else { return };
        if self.side_view == SideView::Extension(index) {
            self.side_view = SideView::Threads;
            self.show_sidebar = false;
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

    /// The containers of the shared host in sight this frame: side bar and bottom panel.
    pub(crate) fn ext_views_in_sight(&self, cx: &App) -> Vec<u16> {
        let panels = self.visible_panels();
        let mut shown = Vec::new();
        if panels.contains(&crate::PanelKind::Sidebar)
            && let SideView::Extension(index) = self.side_view
            && self.ext_place(index, cx) == ExtPlace::Left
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
}
