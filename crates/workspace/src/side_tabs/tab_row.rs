//! The row of view tabs over the sidebar: Files, Threads, Git, Search, Extensions, the pinned extensions that fit,
//! then ⋯. A view opened from the ⋯ menu shows as a named tab before the gap, with ⋯ lit.

use ext_host_ui::ViewContainer;
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenuItem};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ui::kit::shell::icon_button::hover_icon;
use ui::kit::shell::side_tabs::{TabMark, side_tab, side_tab_row};
use ui::kit::shell::tabs::{TAB_HEIGHT, raised_tab_fill};
use ui_probe::ProbeExt as _;

use super::ActivityMenu;
use crate::MiraiWindow;
use crate::ext_places::ExtPlace;
use crate::keymap::{FocusProjectSearch, KEY_CONTEXT, OpenExtensions, ShowSourceControl, ToggleProjectPanel, ToggleSidebar};
use crate::layout_regions::SideView;

const ICON_TAB_WIDTH: Pixels = px(32.);
const NAME_MAX_WIDTH: Pixels = px(96.);
/// The row with its padding and gaps, one named tab, four icon tabs and ⋯.
const BASE_ROW_WIDTH: f32 = 296.;
const PINNED_TAB_WIDTH: f32 = 34.;
const MAX_PINNED_TABS: usize = 2;

impl MiraiWindow {
    pub(crate) fn render_side_tabs(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let pinned = self.pinned_tab_containers(cx);
        let extra = self.menu_view_tab(&pinned, cx);
        let more_lit = extra.is_some() || self.activity_menu_open(ActivityMenu::More);
        let pinned_tabs: Vec<AnyElement> = pinned.iter().map(|(index, container)| self.extension_tab(*index, container, cx)).collect();
        side_tab_row(cx)
            .child(self.view_tab("project-panel-toggle", "folder", "Files", SideView::Explorer, TabMark::None, &ToggleProjectPanel, cx))
            .child(self.view_tab("side-threads", "threads", "Threads", SideView::Threads, self.threads_mark(), &ToggleSidebar, cx))
            .child(self.view_tab("side-git", "branch", "Git", SideView::Git, self.git_mark(cx), &ShowSourceControl, cx))
            .child(self.view_tab("side-search", "search", "Search", SideView::Search, TabMark::None, &FocusProjectSearch, cx))
            .child(self.extensions_tab(cx))
            .children(pinned_tabs)
            .children(extra)
            .child(div().flex_1())
            .child(self.more_tab(more_lit, cx))
            .probe("activity-bar", "panel", "")
    }

    #[allow(clippy::too_many_arguments)]
    fn view_tab(&self, id: &'static str, icon: &'static str, label: &'static str, view: SideView, mark: TabMark, action: &dyn Action, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        side_tab(id, icon, label, self.side_view == view, mark, cx)
            .tooltip(tab_tooltip(label, action))
            .on_click(cx.listener(move |this, _, _, cx| this.show_side_view(view, cx)))
    }

    fn extensions_tab(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        side_tab("side-extensions", "extensions", "Extensions", self.side_view == SideView::Extensions, TabMark::None, cx)
            .tooltip(tab_tooltip("Extensions", &OpenExtensions))
            .on_click(cx.listener(|this, _, window, cx| this.open_extensions(window, cx)))
    }

    fn threads_mark(&self) -> TabMark {
        let waiting = self.hub.read().threads.iter().any(|thread| !thread.archived && thread.pending_permission.is_some());
        if waiting { TabMark::NeedsYou } else { TabMark::None }
    }

    fn git_mark(&self, cx: &App) -> TabMark {
        if self.git_panel.read(cx).changed_count() > 0 { TabMark::Has } else { TabMark::None }
    }

    /// The pinned extensions that get their own tab: the first ones that fit beside the views.
    fn pinned_tab_containers(&self, cx: &App) -> Vec<(u16, ViewContainer)> {
        let width = if self.sidebar_width > 0. { self.sidebar_width } else { f32::from(theme::sizes::SIDEBAR_WIDTH) };
        self.ext_containers(cx)
            .into_iter()
            .filter(|(_, container)| self.ext_pinned(&container.id))
            .take(pinned_tab_room(width))
            .map(|(index, container)| (index as u16, container))
            .collect()
    }

    /// The named tab for a view that has no tab of its own: Problems, Testing, Debug or an extension's view.
    fn menu_view_tab(&self, pinned: &[(u16, ViewContainer)], cx: &mut Context<Self>) -> Option<AnyElement> {
        let (id, icon, label) = match self.side_view {
            SideView::Problems => ("side-problems", "error", "Problems"),
            SideView::Testing => ("side-testing", "check", "Testing"),
            SideView::Debug => ("side-debug", "code", "Debug"),
            SideView::Extension(open) if !pinned.iter().any(|(index, _)| *index == open) => {
                let (_, container) = self.ext_containers(cx).into_iter().find(|(index, _)| *index == usize::from(open))?;
                return Some(self.extension_tab(open, &container, cx));
            }
            _ => return None,
        };
        Some(side_tab(id, icon, label, true, TabMark::None, cx).into_any_element())
    }

    /// An extension's tab with its own icon: drag it or right-click it to move the view elsewhere.
    fn extension_tab(&self, index: u16, container: &ViewContainer, cx: &mut Context<Self>) -> AnyElement {
        let palette = theme::palette(cx);
        let active = self.side_view == SideView::Extension(index) || self.ext_container_shown(index, cx);
        let color = if active { palette.text } else { palette.text_muted };
        let title = SharedString::from(container.title.clone());
        let tooltip_title = title.clone();
        let drag = crate::ext_drag::ExtContainerDrag { index, title: title.clone() };
        let drag_view = cx.entity().downgrade();
        let menu_view = cx.entity();
        let current = self.ext_place(index, cx);
        div()
            .id(SharedString::from(format!("ext-container-{index}")))
            .flex()
            .flex_none()
            .h(TAB_HEIGHT)
            .items_center()
            .justify_center()
            .gap(px(6.))
            .rounded(ui::kit::tokens::radius_lg())
            .cursor_pointer()
            .font_weight(FontWeight::MEDIUM)
            .text_color(color)
            .map(|tab| if active { raised_tab_fill(tab.px(px(9.)), cx) } else { tab.w(ICON_TAB_WIDTH).hover(move |tab| tab.bg(palette.hover)) })
            .child(crate::extension_glue::ext_activity_icon(container.icon.as_deref(), color, ui::kit::tokens::ICON))
            .when(active, |tab| tab.child(div().max_w(NAME_MAX_WIDTH).truncate().child(title)))
            .tooltip(move |window, cx| Tooltip::new(tooltip_title.clone()).build(window, cx))
            .on_click(cx.listener(move |this, _, _, cx| this.click_extension_tab(index, cx)))
            .on_drag(drag, move |drag, _, _, cx| {
                let _ = drag_view.update(cx, |this, cx| {
                    this.ext_dragging = true;
                    cx.notify();
                });
                cx.new(|_| drag.clone())
            })
            .context_menu(move |menu, _, _| {
                let mut menu = menu;
                for place in [ExtPlace::Left, ExtPlace::Right, ExtPlace::Bottom] {
                    let view = menu_view.clone();
                    menu = menu.item(PopupMenuItem::new(place.label()).checked(place == current).on_click(move |_, _, cx| view.update(cx, |this, cx| this.move_ext_container(index, place, cx))));
                }
                ui::picker_menu(menu)
            })
            .into_any_element()
    }

    /// In the side bar the view stays open; in the right or bottom panel a second click hides it.
    fn click_extension_tab(&mut self, index: u16, cx: &mut Context<Self>) {
        if self.ext_place(index, cx) == ExtPlace::Left {
            self.reveal_ext_container(index, cx);
        } else {
            self.toggle_ext_container(index, cx);
        }
    }

    fn more_tab(&self, lit: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = theme::palette(cx);
        let color = if lit { palette.text } else { palette.text_muted };
        let button = div()
            .id("activity-more")
            .group("activity-more")
            .flex()
            .flex_none()
            .w(ICON_TAB_WIDTH)
            .h(TAB_HEIGHT)
            .items_center()
            .justify_center()
            .rounded(ui::kit::tokens::radius_lg())
            .cursor_pointer()
            .map(|tab| if lit { raised_tab_fill(tab, cx) } else { tab.hover(move |tab| tab.bg(palette.hover)) })
            .child(hover_icon("more", color, palette.text, "activity-more".into()))
            .tooltip(|window, cx| Tooltip::new("More views").build(window, cx))
            .on_click(cx.listener(|this, _, window, cx| this.toggle_activity_menu(ActivityMenu::More, window, cx)));
        let menu = self.activity_menu_open(ActivityMenu::More).then(|| self.render_activity_more_menu(cx));
        self.activity_menu_anchor(ActivityMenu::More, button, menu, cx)
    }
}

fn tab_tooltip(text: &'static str, action: &dyn Action) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let action = action.boxed_clone();
    move |window, cx| Tooltip::new(text).action(action.as_ref(), Some(KEY_CONTEXT)).build(window, cx)
}

fn pinned_tab_room(sidebar_width: f32) -> usize {
    (((sidebar_width - BASE_ROW_WIDTH) / PINNED_TAB_WIDTH).max(0.) as usize).min(MAX_PINNED_TABS)
}

#[cfg(test)]
mod tests {
    use super::pinned_tab_room;

    #[::core::prelude::v1::test]
    fn pinned_tabs_appear_only_while_they_fit() {
        assert_eq!(pinned_tab_room(240.), 0);
        assert_eq!(pinned_tab_room(335.), 1);
        assert_eq!(pinned_tab_room(600.), 2);
    }
}
