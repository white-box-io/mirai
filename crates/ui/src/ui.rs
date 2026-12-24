//! Shared pieces used by the thread view and the Claude panel, so both look the same.

mod animated_view;
pub mod animation_gate;
pub mod app_assets;
pub mod app_setup;
pub mod brand;
mod code_copy;
pub mod mermaid_block;
pub mod kit;
pub mod motion;
pub mod synara;
pub mod working_animation;

pub use brand::brand_icon;
pub use code_copy::code_block_bar;
pub use working_animation::{drive_loader, working_loader};
use working_animation::wave;

use agent::thread::ChatItem;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::text::TextView;
use gpui_kit::component::menu::PopupMenu;
use gpui_kit::component::{ActiveTheme as _, Icon, Side, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::sync::Arc;

/// One of Mirai's own icons from `assets/icons/`, drawn at the standard 18 px.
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

/// One chat item, styled like Zed's agent panel.
/// `sent` is the time label of a message you sent, shown with Copy on hover.
/// `extra_actions` are small buttons (branch, restore) shown next to Copy on hover.
pub fn chat_item(index: usize, item: &ChatItem, sent: Option<String>, key: &str, open_path: &OpenPath, extra_actions: Vec<AnyElement>, cx: &App) -> AnyElement {
    let theme = cx.theme();
    match item {
        ChatItem::User(text) => {
            let group = SharedString::from(format!("{key}-sent-{index}"));
            // Square, like the rest of Mirai: a quiet fill with a hairline edge.
            let bubble = div()
                .px_3p5()
                .py_2p5()
                .bg(theme.secondary)
                .border_1()
                .border_color(synara::hairline(theme))
                .child(TextView::markdown(SharedString::from(format!("{key}-{index}")), text.clone()).selectable(true).text_size(synara::ui_size(cx)));
            // Copy and the time sit left of the bubble on hover, so they add no height.
            let actions = h_flex()
                .gap_1()
                .items_center()
                .flex_none()
                .opacity(0.)
                .group_hover(group.clone(), |style| style.opacity(1.))
                .children(sent.map(|label| div().text_size(synara::ui_xs_size(cx)).text_color(theme.muted_foreground).child(label)))
                .children(extra_actions)
                .child(copy_button(format!("{key}-copy-{index}"), "Copy message", text));
            h_flex()
                .group(group)
                .w_full()
                .justify_end()
                .items_center()
                .gap_1()
                .pt_4()
                .child(actions)
                .child(div().max_w(relative(0.8)).child(bubble))
                .into_any_element()
        }
        ChatItem::Agent(text) => {
            let open_path = open_path.clone();
            let group = SharedString::from(format!("{key}-reply-{index}"));
            // Copy sits in a short row under the reply, never over the text.
            v_flex()
                .group(group.clone())
                .w_full()
                .pt_1()
                .child(
                    TextView::markdown(SharedString::from(format!("{key}-{index}")), text.clone())
                        .selectable(true)
                        .text_size(synara::ui_size(cx))
                        .code_block_actions(|block, window, cx| mermaid_block::code_block_actions(block.lang(), &block.code(), window, cx))
                        .code_block_view(|block, window, cx| mermaid_block::view(block.lang(), &block.code(), window, cx))
                        .on_link_click(move |url, _, window, cx| open_path(url, window, cx)),
                )
                .child(h_flex().h(ICON_BUTTON).opacity(0.).group_hover(group, |style| style.opacity(1.)).child(copy_button(format!("{key}-copy-{index}"), "Copy reply", text)).children(extra_actions))
                .into_any_element()
        }
        ChatItem::Thought(text) => thought_block(text, cx).into_any_element(),
        ChatItem::Tool { title, kind, status, .. } => tool_row(SharedString::from(format!("{key}-tool-{index}")), title, kind, status, Some(open_path), cx).into_any_element(),
        ChatItem::Note(text) => note_line(text, cx).into_any_element(),
        ChatItem::Checks { results, skipped } => checks_line(results, skipped, cx).into_any_element(),
        ChatItem::Plan(text) | ChatItem::Compacted(text) => v_flex()
            .w_full()
            .gap_1()
            .child(div().text_xs().text_color(theme.muted_foreground).child(if matches!(item, ChatItem::Plan(_)) { PLAN_TITLE } else { COMPACTED_TITLE }))
            .child(TextView::markdown(SharedString::from(format!("{key}-{index}")), text.clone()).selectable(true).text_size(synara::ui_size(cx)))
            .into_any_element(),
        ChatItem::Cached { text, saved_at } => {
            let open_path = open_path.clone();
            let saved = agent::thread::time_label(*saved_at).unwrap_or_default();
            v_flex()
                .w_full()
                .gap_1()
                .child(
                    h_flex()
                        .gap_1p5()
                        .items_center()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(crate::mirai_icon("clock").xsmall())
                        .child(format!("Cached answer · {saved}")),
                )
                .child(
                    TextView::markdown(SharedString::from(format!("{key}-{index}")), text.clone())
                        .selectable(true)
                        .text_size(synara::ui_size(cx))
                        .on_link_click(move |url, _, window, cx| open_path(url, window, cx)),
                )
                .child(h_flex().gap_1().children(extra_actions))
                .into_any_element()
        }
        ChatItem::Error(text) => h_flex()
            .gap_2()
            .items_start()
            .px_3()
            .py_2()
            .border_l_2()
            .border_color(theme.danger)
            .bg(theme.danger.opacity(0.07))
            .text_sm()
            .text_color(theme.danger)
            .child(div().pt_0p5().child(crate::mirai_icon("warning").small()))
            .child(div().flex_1().min_w_0().child(text.clone()))
            .into_any_element(),
    }
}

/// The agent's thinking: quiet text on a thin rule, paragraphs kept, nothing cut, so it reads like notes.
fn thought_block(text: &str, cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    let paragraphs = text.split("\n\n").map(|paragraph| paragraph.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|paragraph| !paragraph.is_empty()).map(|paragraph| div().whitespace_normal().child(paragraph));
    v_flex()
        .w_full()
        .min_w_0()
        .gap_1p5()
        .py_0p5()
        .pl_3()
        .border_l_1()
        .border_color(theme.border)
        .text_size(synara::ui_sm_size(cx))
        .line_height(relative(1.55))
        .text_color(theme.muted_foreground)
        .children(paragraphs)
}

fn copy_button(id: String, tooltip: &'static str, text: &str) -> Button {
    let copied = text.to_string();
    Button::new(SharedString::from(id)).ghost().with_size(ICON_BUTTON).icon(crate::mirai_icon("copy")).tooltip(tooltip).on_click(move |_, _, cx| {
        agent::sounds::play(agent::sounds::Sound::Copied);
        cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()))
    })
}

/// "moved to OpenCode 01", "model → …": one quiet line.
fn note_line(text: &str, cx: &App) -> impl IntoElement {
    notice_line(text, 1, cx)
}

/// "Checks: php lint ✓ / cargo check ✗": each name with a check or cross icon, no dots.
pub fn checks_line(results: &[(String, bool)], skipped: &[String], cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    let mut line = h_flex().w_full().flex_wrap().justify_center().items_center().gap_x_1p5().py_0p5().text_xs().text_color(theme.muted_foreground.opacity(0.8)).child("Checks:");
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
        .text_color(theme.muted_foreground.opacity(0.8))
        .child(crate::mirai_icon("refresh").xsmall())
        .child(label)
}

/// A tool call on one line: icon by kind, title, status.
pub fn tool_row(id: SharedString, title: &str, kind: &str, status: &str, open_path: Option<&OpenPath>, cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    let file_kind = matches!(kind, "read" | "edit" | "delete" | "move");
    let mono = theme.mono_font_family.clone();
    let verb_and_target = split_title_path(title).or_else(|| title.trim().split_once(' '));
    let title_part = match (file_kind, open_path, verb_and_target) {
        (true, Some(open_path), Some((label, path))) => {
            let open_path = open_path.clone();
            let target = path.to_string();
            h_flex()
                .flex_1()
                .min_w_0()
                .gap_2()
                .overflow_hidden()
                .child(div().flex_none().text_color(theme.muted_foreground).child(label.to_string()))
                .child(
                    div()
                        .id(id)
                        .truncate()
                        .font_family(mono)
                        .text_color(theme.foreground)
                        .cursor_pointer()
                        .hover(|style| style.underline())
                        .child(path.to_string())
                        .on_click(move |_, window, cx| open_path(&target, window, cx)),
                )
                .into_any_element()
        }
        (_, _, Some((label, target))) => h_flex()
            .flex_1()
            .min_w_0()
            .gap_2()
            .overflow_hidden()
            .child(div().flex_none().text_color(theme.muted_foreground).child(label.to_string()))
            .child(div().truncate().font_family(mono).text_color(theme.foreground).child(target.to_string()))
            .into_any_element(),
        _ => div().flex_1().truncate().font_family(mono).text_color(theme.foreground).child(title.to_string()).into_any_element(),
    };
    let status_part = match status {
        "completed" => crate::mirai_icon("check").xsmall().text_color(theme.muted_foreground.opacity(0.8)).into_any_element(),
        "failed" => crate::mirai_icon("x-circle").xsmall().text_color(theme.danger).into_any_element(),
        _ => spinner(theme.muted_foreground).into_any_element(),
    };
    // A flat line, not a boxed card: the step list reads as one calm column.
    let hover = theme.list_hover;
    h_flex()
        .w_full()
        .h(px(26.))
        .px(px(8.))
        .gap_2()
        .items_center()
        .text_size(synara::ui_sm_size(cx))
        .hover(move |style| style.bg(hover))
        .child(title_part)
        .child(status_part)
}

/// "Read vcard/router.php" -> ("Read", "vcard/router.php"): the last word, when it looks like a path.
fn split_title_path(title: &str) -> Option<(&str, &str)> {
    let (label, path) = title.trim().rsplit_once(' ')?;
    let looks_like_path = path.contains('/') || path.contains('\\') || path.contains('.');
    looks_like_path.then_some((label, path))
}

/// The agent's step list.
pub fn plan(steps: &[(String, String)], cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    let mut list = v_flex().gap_1().p_2().border_1().border_color(theme.border).child(div().text_xs().font_weight(FontWeight::MEDIUM).child("Plan"));
    for (step, status) in steps {
        let icon = match status.as_str() {
            "completed" => crate::mirai_icon("check-circle"),
            "in_progress" => crate::mirai_icon("loader"),
            _ => crate::mirai_icon("circle"),
        };
        list = list.child(h_flex().gap_2().items_center().text_xs().child(Icon::new(icon).small()).child(step.clone()));
    }
    list
}

/// "working · 1:05" under a running conversation.
pub fn working_line(seconds: u64, cx: &mut App) -> AnyElement {
    let theme = cx.theme();
    let (foreground, primary, muted) = (theme.foreground, theme.primary, theme.muted_foreground);
    let mono_font = theme.mono_font_family.clone();
    let elapsed = if seconds < 60 { format!("{seconds}s") } else { format!("{}:{:02}", seconds / 60, seconds % 60) };
    animation_gate::animate_in_own_view(cx, "working-line", move || {
        let label = animation_gate::animate_while_active(
            div().font_weight(FontWeight::MEDIUM).text_color(foreground).child("Working"),
            "working-label",
            1400,
            |label, delta| label.opacity(0.55 + 0.45 * wave(delta)),
        );
        h_flex()
            .gap_2p5()
            .items_center()
            .text_sm()
            .child(working_loader(agent::store::working_animation(), primary))
            .child(label)
            .child(div().text_xs().font_family(mono_font.clone()).text_color(muted).child(elapsed.clone()))
            .into_any_element()
    })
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
