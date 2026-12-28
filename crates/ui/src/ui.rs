//! Shared pieces used by the thread view and the Claude panel, so both look the same.

mod animated_view;
pub mod animation_gate;
pub mod app_assets;
pub mod app_setup;
pub mod brand;
pub mod chat;
mod code_copy;
pub mod mermaid_block;
pub mod kit;
pub mod motion;
pub mod synara;
pub mod working_animation;

pub use brand::brand_icon;
pub use chat::{chat_card, chat_item, live_tool_parts, plan, tool_row, tool_step, user_bubble, working_line, working_row};
pub use code_copy::code_block_bar;
pub use working_animation::{drive_loader, working_loader};

use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::menu::PopupMenu;
use gpui_kit::component::{ActiveTheme as _, Icon, Side, Sizable as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::sync::Arc;

/// One of Mirai's own icons from `assets/icons/`, drawn at the standard 16 px.
pub fn mirai_icon(name: &'static str) -> Icon {
    Icon::empty().path(format!("mirai-icons/{name}.svg")).size(kit::tokens::ICON)
}

/// Icon-only buttons, like Zed's IconButton: a 22 px hit area with a ~16 px icon (gpui-kit draws icons at 75%).
pub const ICON_BUTTON: Pixels = px(28.);
/// Buttons on the left activity strip: a bigger target, like VS Code's activity bar.
pub const ACTIVITY_BUTTON: Pixels = px(28.);

/// Every dropdown and picker goes through this, so they all match Zed's context menu:
/// 14 px rows (26 px tall), 200 px minimum width, a scrolling list, the check mark on the right.
pub fn picker_menu(menu: PopupMenu) -> PopupMenu {
    menu.min_w(theme::sizes::MENU_MIN_WIDTH).max_h(theme::sizes::MENU_MAX_HEIGHT).scrollable(true).searchable(true).check_side(Side::Right)
}

/// Heading of the summary item a compacted thread shows.
pub const COMPACTED_TITLE: &str = "Compacted — summary";
pub const PLAN_TITLE: &str = "Plan";

/// Called with a link target or file path the user clicked in a thread.
pub type OpenPath = Arc<dyn Fn(&str, &mut Window, &mut App) + Send + Sync>;

static MAIN_OPENER: std::sync::Mutex<Option<OpenPath>> = std::sync::Mutex::new(None);

/// The main window registers how it opens a link or path (files in the editor, web pages in its browser tab).
pub fn set_main_opener(open: OpenPath) {
    if let Ok(mut slot) = MAIN_OPENER.lock() {
        *slot = Some(open);
    }
}

/// Opens a link or path clicked anywhere (another window too) inside Mirai; the system only when no main window is up.
pub fn open_in_mirai(target: &str, window: &mut Window, cx: &mut App) {
    let open = MAIN_OPENER.lock().ok().and_then(|slot| slot.clone());
    match open {
        Some(open) => open(target, window, cx),
        None => cx.open_url(target),
    }
}

/// "Checks: php lint ✓ / cargo check ✗": each name with a check or cross icon, no dots.
pub fn checks_line(results: &[(String, bool)], skipped: &[String], cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    let mut line = h_flex().w_full().flex_wrap().justify_center().items_center().gap_x_1p5().py_0p5().text_xs().text_color(theme.muted_foreground).child("Checks:");
    for (position, (name, passed)) in results.iter().enumerate() {
        if position > 0 {
            line = line.child("/");
        }
        let (icon, color) = if *passed { ("check", theme.success) } else { ("close", theme.danger) };
        line = line.child(h_flex().gap_1().items_center().child(name.clone()).child(div().text_color(color).child(crate::mirai_icon(icon).xsmall())));
    }
    for (position, note) in skipped.iter().enumerate() {
        if position > 0 || !results.is_empty() {
            line = line.child("/");
        }
        line = line.child(format!("skipped: {note}"));
    }
    line
}

/// A system notice outside the step list: small centered dim line with an icon; `count` > 1 adds "×N".
pub fn notice_line(text: &str, count: usize, cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    let label = if count > 1 { format!("{text} ×{count}") } else { text.to_string() };
    h_flex()
        .w_full()
        .justify_center()
        .items_center()
        .gap_1p5()
        .py_0p5()
        .text_xs()
        .text_color(theme.muted_foreground)
        .child(crate::mirai_icon("refresh").xsmall())
        .child(label)
}

/// A small circle that keeps turning while something runs.
pub fn spinner(color: Hsla) -> impl IntoElement {
    Spinner::new().icon(crate::mirai_icon("loader")).ease(linear).small().color(color)
}

/// Joined group frame for `segment` buttons: hairline border, square corners.
pub fn segmented(cx: &App) -> Div {
    h_flex().flex_none().rounded(kit::tokens::button_radius()).border_1().border_color(kit::tokens::border(cx)).overflow_hidden()
}

/// One option of a `segmented` group: selected is a quiet secondary fill, the rest are muted with a hover row.
pub fn segment(id: impl Into<SharedString>, label: impl Into<SharedString>, selected: bool, first: bool, cx: &App) -> Stateful<Div> {
    let theme = cx.theme();
    let hover_fill = kit::tokens::row_hover(cx);
    div()
        .id(id.into())
        .h(px(26.))
        .px_3()
        .flex()
        .items_center()
        .text_size(kit::tokens::text_ui(cx))
        .cursor_pointer()
        .border_color(kit::tokens::border(cx))
        .when(!first, |option| option.border_l_1())
        .when(selected, |option| option.bg(kit::tokens::secondary_fill(cx)).text_color(theme.foreground))
        .when(!selected, |option| option.text_color(theme.muted_foreground).hover(move |style| style.bg(hover_fill)))
        .child(label.into())
}

/// A tab being dragged to a new place in its own strip (`strip` keeps strips apart).
#[derive(Clone)]
pub struct DraggedTab {
    pub strip: &'static str,
    pub index: usize,
    pub title: SharedString,
}

impl Render for DraggedTab {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        div().px_3().py_1().text_sm().rounded(theme.radius).bg(theme.tab_active).text_color(theme.tab_active_foreground).border_1().border_color(theme.border).child(self.title.clone())
    }
}

/// Lets a tab be dragged; another tab of the same strip shows a drop mark while it hovers.
pub fn draggable_tab(tab: Stateful<Div>, strip: &'static str, index: usize, title: impl Into<SharedString>) -> Stateful<Div> {
    let dragged = DraggedTab { strip, index, title: title.into() };
    tab.on_drag(dragged, |dragged, _, _, cx| cx.new(|_| dragged.clone()))
        .drag_over::<DraggedTab>(move |style, dragged, _, cx| if dragged.strip == strip { style.bg(cx.theme().drop_target) } else { style })
}

/// Moves `items[from]` to `to` and returns where the active tab is now.
pub fn reorder_tabs<T>(items: &mut Vec<T>, active: usize, from: usize, to: usize) -> usize {
    if from == to || from >= items.len() || to >= items.len() {
        return active;
    }
    let item = items.remove(from);
    items.insert(to, item);
    if active == from {
        to
    } else if from < active && to >= active {
        active - 1
    } else if from > active && to <= active {
        active + 1
    } else {
        active
    }
}

/// Grey one-liner for empty lists and hints.
pub fn muted_row(label: impl Into<SharedString>, cx: &App) -> Div {
    h_flex().px_2().text_xs().text_color(cx.theme().muted_foreground).child(label.into())
}
