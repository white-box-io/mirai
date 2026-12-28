//! Dragging an extension's tab to another place, like VS Code: while it drags, three drop zones
//! cover the window (left side bar, right panel, bottom panel) and the one under the pointer lights up. Native
//! webviews hide during the drag so the zones get the mouse.

use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::*;

use crate::MiraiWindow;
use crate::ext_places::ExtPlace;

/// What a dragged extension tab carries.
#[derive(Clone)]
pub(crate) struct ExtContainerDrag {
    pub index: u16,
    pub title: SharedString,
}

impl Render for ExtContainerDrag {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        h_flex()
            .px_2()
            .py_1()
            .gap_1p5()
            .items_center()
            .rounded(ui::kit::tokens::radius_md())
            .border_1()
            .border_color(theme.border)
            .bg(theme.popover)
            .shadow_md()
            .text_size(ui::kit::tokens::text_ui_sm(cx))
            .text_color(theme.popover_foreground)
            .child(ui::mirai_icon("extensions"))
            .child(self.title.clone())
    }
}

impl MiraiWindow {
    /// Whether an extension icon is being dragged now.
    pub(crate) fn ext_drag_active(&self, cx: &App) -> bool {
        self.ext_dragging && cx.has_active_drag()
    }

    /// The drop zones over the window while an icon drags; nothing otherwise.
    pub(crate) fn render_ext_drop_zones(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.ext_dragging && !cx.has_active_drag() {
            self.ext_dragging = false;
        }
        if !self.ext_dragging {
            return None;
        }
        let zone = |id: &'static str, label: &'static str, place: ExtPlace, cx: &mut Context<Self>| {
            let accent = cx.theme().ring;
            let border = cx.theme().border;
            div()
                .id(id)
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .rounded(ui::kit::tokens::radius_lg())
                .border_2()
                .border_dashed()
                .border_color(border)
                .bg(cx.theme().background.opacity(0.55))
                .text_size(ui::kit::tokens::text_ui(cx))
                .text_color(cx.theme().muted_foreground)
                .drag_over::<ExtContainerDrag>(move |style, _, _, _| style.bg(accent.opacity(0.18)).border_color(accent))
                .on_drop(cx.listener(move |this, drag: &ExtContainerDrag, _, cx| {
                    this.ext_dragging = false;
                    this.move_ext_container(drag.index, place, cx);
                }))
                .child(label)
        };
        let left = zone("ext-drop-left", "Left side bar", ExtPlace::Left, cx);
        let right = zone("ext-drop-right", "Right panel", ExtPlace::Right, cx);
        let bottom = zone("ext-drop-bottom", "Bottom panel", ExtPlace::Bottom, cx);
        let layer = v_flex()
            .absolute()
            .top(px(40.))
            .bottom(px(28.))
            .left_0()
            .right_0()
            .p_3()
            .gap_3()
            .child(h_flex().flex_1().min_h_0().gap_3().child(div().w(relative(0.3)).h_full().child(left)).child(div().flex_1()).child(div().w(relative(0.3)).h_full().child(right)))
            .child(div().h(relative(0.28)).w_full().child(bottom));
        Some(layer.into_any_element())
    }
}
