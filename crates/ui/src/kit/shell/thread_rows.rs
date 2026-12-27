//! Thread rows of the sidebar: compact and detailed, with the right-hand status.

use crate::synara;
use gpui_kit::component::theme::Theme;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

/// Icon width plus the gap, so lines 2 and 3 start under the title.
const DETAIL_TEXT_INDENT: Pixels = px(20.);

/// What the right side of a thread row says.
pub enum ThreadMeta {
    NeedsYou,
    Running,
    Idle(String),
}

/// What a thread row shows. `icon` is the provider logo or terminal glyph.
pub struct ThreadRowLook {
    pub id: String,
    pub selected: bool,
    pub indent: Pixels,
    pub icon: AnyElement,
    pub title: SharedString,
    pub meta: AnyElement,
    pub checkbox: Option<AnyElement>,
}

/// The extra lines of a detailed row.
pub struct DetailLines {
    pub unread: bool,
    pub agent_line: SharedString,
    pub last_reply: SharedString,
}

/// A spinner that keeps turning; `key` keeps one animation per thread.
pub fn running_spinner(key: &str, color: Hsla, cx: &mut App) -> AnyElement {
    let key = SharedString::from(format!("spinner-{key}"));
    crate::animation_gate::animate_in_own_view(cx, key.clone(), move || {
        crate::animation_gate::animate_while_active(
            svg().path("mirai-icons/loader.svg").size(px(12.)).flex_none().text_color(color),
            key.clone(),
            900,
            |spinner, progress| spinner.with_transformation(Transformation::rotate(percentage(progress))),
        )
    })
}

/// Right side of a thread row: "Needs you", a spinner while running (the word "Running" in detailed rows), else the idle time.
pub fn thread_meta(meta: ThreadMeta, thread_id: &str, running_label: bool, theme: &Theme, cx: &mut App) -> AnyElement {
    let small_text = synara::ui_xs_size(cx);
    match meta {
        ThreadMeta::NeedsYou => div().flex_none().text_size(small_text).text_color(theme::palette(cx).amber).child("Needs you").into_any_element(),
        ThreadMeta::Running if !running_label => running_spinner(thread_id, theme.primary, cx),
        ThreadMeta::Running => div().flex_none().text_size(small_text).text_color(theme.muted_foreground).child("Running").into_any_element(),
        ThreadMeta::Idle(since) => div().flex_none().font_family(theme.mono_font_family.clone()).text_size(px(12.)).text_color(theme.muted_foreground).child(since).into_any_element(),
    }
}

/// One line per thread. Chain `.probe`, `.on_click` and `.context_menu` on the result.
pub fn compact_thread_row(look: ThreadRowLook, window: &mut Window, cx: &mut App) -> Stateful<Div> {
    let row = synara::sidebar_row(format!("thread-{}", look.id), look.selected, window, cx);
    let theme = cx.theme().clone();
    let palette = theme::palette(cx);
    let title_color = if look.selected { palette.text } else { palette.text_soft };
    let title_weight = if look.selected { FontWeight::MEDIUM } else { FontWeight::NORMAL };
    row.group("thread-row")
        .h(px(30.))
        .when(look.selected, |row| row.bg(palette.active))
        .pl(look.indent)
        .children(look.checkbox)
        .child(look.icon)
        .child(div().flex_1().min_w_0().truncate().text_size(synara::ui_size(cx)).font_weight(title_weight).text_color(title_color).child(look.title))
        .child(look.meta)
}

/// Three lines per thread: title, agent and model, last reply. Chain `.probe`, `.on_click` and `.context_menu`.
pub fn detailed_thread_row(look: ThreadRowLook, lines: DetailLines, window: &mut Window, cx: &mut App) -> Stateful<Div> {
    let row = synara::sidebar_row(format!("thread-{}", look.id), look.selected, window, cx);
    let theme = cx.theme().clone();
    let small_text = synara::ui_xs_size(cx);
    let palette = theme::palette(cx);
    let title_weight = if lines.unread || look.selected { FontWeight::MEDIUM } else { FontWeight::NORMAL };
    let title_color = if lines.unread || look.selected { palette.text } else { palette.text_soft };
    let title_line = h_flex()
        .w_full()
        .gap_2()
        .items_center()
        .child(div().flex_none().child(look.icon))
        .child(div().flex_1().min_w_0().truncate().text_size(synara::ui_size(cx)).font_weight(title_weight).text_color(title_color).child(look.title))
        .child(look.meta);
    let agent_text = div().w_full().pl(DETAIL_TEXT_INDENT).truncate().text_size(small_text).text_color(theme.muted_foreground).child(lines.agent_line);
    let has_reply = !lines.last_reply.is_empty();
    let body = v_flex().flex_1().min_w_0().gap_0p5().child(title_line).child(agent_text).when(has_reply, |column| {
        column.child(div().w_full().pl(DETAIL_TEXT_INDENT).truncate().text_size(small_text).text_color(theme.muted_foreground).child(lines.last_reply))
    });
    row.group("thread-row")
        .h_auto()
        .py_1p5()
        .items_start()
        .when(look.selected, |row| row.bg(palette.active))
        .pl(look.indent)
        .children(look.checkbox.map(|checkbox| div().pt(px(2.)).child(checkbox)))
        .child(body)
}
