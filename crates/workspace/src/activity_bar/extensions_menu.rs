//! The Extensions menu: PINNED extensions (their buttons sit on the strip), the other INSTALLED ones, then
//! "Browse extensions" (the Extensions view, Ctrl+Shift+X). A row shows that extension's view; the pin at its right
//! end pins or unpins it. Rows are the view containers extensions contribute, the things that can be shown.

use ext_host_ui::ViewContainer;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::Icon;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ui::kit::shell::launcher_menu::{PIN_ICON, launcher_heading, launcher_icon, launcher_row, launcher_separator, launcher_surface};

use super::ActivityMenu;
use super::more_menu::Shortcuts;
use crate::MiraiWindow;
use crate::keymap::OpenExtensions;
use crate::layout_regions::SideView;

const EXTENSIONS_MENU_WIDTH: Pixels = px(268.);
const ROW_ICON: Pixels = px(16.);
const PIN_BUTTON: Pixels = px(20.);
/// Long lists scroll; the headings scroll with them.
const LIST_MAX_HEIGHT: Pixels = px(420.);

impl MiraiWindow {
    /// The Extensions button is lit while its menu is open, the Extensions view shows, or an extension without a
    /// button of its own shows (so the strip still says where it came from).
    pub(crate) fn extensions_menu_lit(&self, cx: &App) -> bool {
        self.activity_menu_open(ActivityMenu::Extensions)
            || self.side_view_shown(SideView::Extensions)
            || self.ext_containers(cx).into_iter().any(|(index, container)| !self.ext_pinned(&container.id) && self.ext_container_shown(index as u16, cx))
    }

    pub(crate) fn render_extensions_menu(&self, cx: &mut Context<Self>) -> AnyElement {
        let (pinned, installed): (Vec<_>, Vec<_>) = self.ext_containers(cx).into_iter().partition(|(_, container)| self.ext_pinned(&container.id));
        let pinned_rows: Vec<AnyElement> = pinned.iter().map(|(index, container)| self.ext_menu_row(*index, container, true, cx)).collect();
        let installed_rows: Vec<AnyElement> = installed.iter().map(|(index, container)| self.ext_menu_row(*index, container, false, cx)).collect();
        let list = div()
            .id("ext-menu-list")
            .max_h(LIST_MAX_HEIGHT)
            .overflow_y_scroll()
            .child(launcher_heading("PINNED", cx))
            .children(group_or_note(pinned_rows, "Pin an extension to keep its button on the bar", cx))
            .child(launcher_separator(cx))
            .child(launcher_heading("INSTALLED", cx))
            .children(group_or_note(installed_rows, "No other extensions with a view", cx));
        launcher_surface(EXTENSIONS_MENU_WIDTH, cx).child(list).child(launcher_separator(cx)).child(self.ext_menu_browse_row(cx)).into_any_element()
    }

    fn ext_menu_browse_row(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let shown = self.side_view_shown(SideView::Extensions);
        let shortcut = Shortcuts::load().of(&OpenExtensions);
        launcher_row("ext-menu-browse", launcher_icon("zed-blocks", shown, cx), "Browse extensions", shortcut, shown, cx).on_click(cx.listener(|this, _, window, cx| {
            this.close_activity_menu(cx);
            this.toggle_extensions(window, cx);
        }))
    }

    fn ext_menu_row(&self, index: usize, container: &ViewContainer, pinned: bool, cx: &mut Context<Self>) -> AnyElement {
        let index = index as u16;
        let shown = self.ext_container_shown(index, cx);
        let theme = cx.theme();
        let icon_color = if shown { theme.primary } else { theme.muted_foreground.opacity(ui::kit::tokens::ICON_OPACITY) };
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
        let tip: &'static str = if pinned { "Unpin from the activity bar" } else { "Pin to the activity bar" };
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

/// The rows, or a muted line when the group is empty.
fn group_or_note(rows: Vec<AnyElement>, note: &'static str, cx: &App) -> Vec<AnyElement> {
    if !rows.is_empty() {
        return rows;
    }
    let theme = cx.theme();
    vec![div().px(px(8.)).py(px(6.)).text_size(ui::kit::scale::TypeStyle::Small.size(cx)).text_color(theme.muted_foreground).child(note).into_any_element()]
}
