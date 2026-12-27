//! The Extensions part of the ⋯ menu: the view containers extensions contribute, pinned ones first, then
//! "Browse extensions". A row shows that view; the pin at its right end pins or unpins its tab.

use ext_host_ui::ViewContainer;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::Icon;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ui::kit::shell::launcher_menu::{PIN_ICON, launcher_icon, launcher_row};

use super::more_menu::Shortcuts;
use crate::MiraiWindow;
use crate::keymap::OpenExtensions;
use crate::layout_regions::SideView;

const ROW_ICON: Pixels = px(16.);
const PIN_BUTTON: Pixels = px(20.);

impl MiraiWindow {
    pub(super) fn extension_menu_rows(&self, keys: &Shortcuts, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (pinned, others): (Vec<_>, Vec<_>) = self.ext_containers(cx).into_iter().partition(|(_, container)| self.ext_pinned(&container.id));
        let mut rows: Vec<AnyElement> = Vec::new();
        rows.extend(pinned.iter().map(|(index, container)| self.ext_menu_row(*index, container, true, cx)));
        rows.extend(others.iter().map(|(index, container)| self.ext_menu_row(*index, container, false, cx)));
        rows.push(self.ext_menu_browse_row(keys, cx).into_any_element());
        rows
    }

    fn ext_menu_browse_row(&self, keys: &Shortcuts, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let shown = self.side_view_shown(SideView::Extensions);
        launcher_row("ext-menu-browse", launcher_icon("extensions", shown, cx), "Browse extensions", keys.of(&OpenExtensions), shown, cx).on_click(cx.listener(|this, _, window, cx| {
            this.close_activity_menu(cx);
            this.open_extensions(window, cx);
        }))
    }

    fn ext_menu_row(&self, index: usize, container: &ViewContainer, pinned: bool, cx: &mut Context<Self>) -> AnyElement {
        let index = index as u16;
        let shown = self.ext_container_shown(index, cx);
        let theme = cx.theme();
        let icon_color = if shown { theme.foreground } else { theme.muted_foreground };
        let icon = crate::extension_glue::ext_activity_icon(container.icon.as_deref(), icon_color, ROW_ICON);
        let group = SharedString::from(format!("ext-menu-row-{index}"));
        launcher_row(ElementId::Name(group.clone()), icon, container.title.clone(), None, shown, cx)
            .group(group.clone())
            .child(self.ext_pin_button(index, container.id.clone(), pinned, group, cx))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.close_activity_menu(cx);
                this.reveal_ext_container(index, cx);
            }))
            .into_any_element()
    }

    /// Filled pin on a pinned row; on an unpinned row an outline pin that shows while the row is hovered.
    fn ext_pin_button(&self, index: u16, container_id: String, pinned: bool, row_group: SharedString, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let hover = theme.foreground.opacity(0.06);
        let icon_path = if pinned { "mirai-icons/zed-pin.svg" } else { "mirai-icons/zed-pin_outline.svg" };
        let tip: &'static str = if pinned { "Unpin from the tab row" } else { "Pin to the tab row" };
        div()
            .id(ElementId::Name(format!("ext-menu-pin-{index}").into()))
            .flex_none()
            .size(PIN_BUTTON)
            .flex()
            .items_center()
            .justify_center()
            .rounded(ui::kit::tokens::radius_picker_option())
            .cursor_pointer()
            .hover(move |pin| pin.bg(hover))
            .when(!pinned, |pin| pin.opacity(0.).group_hover(row_group, |pin| pin.opacity(1.)))
            .child(Icon::empty().path(icon_path).size(PIN_ICON).text_color(theme.muted_foreground))
            .tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(tip).build(window, cx))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.toggle_ext_pin(&container_id, cx);
            }))
    }
}
