//! One chat item: your bubble, the agent's text, thinking, notes, errors and folded summaries.

use agent::thread::ChatItem;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::text::{TextView, TextViewStyle};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit::*;

use crate::kit::tokens;
use crate::{COMPACTED_TITLE, ICON_BUTTON, OpenPath, PLAN_TITLE, mermaid_block, synara};

const CHAT_LINE_HEIGHT: Pixels = px(22.);

/// Inline code sits on the raised fill in the reading text colour.
pub(crate) fn reply_text_style(cx: &App) -> TextViewStyle {
    let palette = theme::palette(cx);
    TextViewStyle { inline_code: HighlightStyle { color: Some(palette.text), background_color: Some(palette.raised), ..Default::default() }, ..Default::default() }
}

/// The raised bubble of a message you sent.
pub(crate) fn user_bubble(cx: &App) -> Div {
    let palette = theme::palette(cx);
    div()
        .min_w_0()
        .px(px(12.))
        .py(px(8.))
        .bg(palette.raised)
        .border_1()
        .border_color(palette.line_strong)
        .rounded(tokens::radius_2xl())
        .text_color(palette.text)
}

fn markdown(id: String, text: &str, cx: &App) -> TextView {
    TextView::markdown(SharedString::from(id), text.to_string()).selectable(true).text_size(synara::ui_lg_size(cx)).line_height(CHAT_LINE_HEIGHT).style(reply_text_style(cx))
}

/// `sent` is the time label of a message you sent, shown with Copy on hover.
/// `extra_actions` are small buttons (branch, restore) shown next to Copy on hover.
pub fn chat_item(index: usize, item: &ChatItem, sent: Option<String>, key: &str, open_path: &OpenPath, extra_actions: Vec<AnyElement>, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let palette = theme::palette(cx);
    match item {
        ChatItem::User(text) => {
            let group = SharedString::from(format!("{key}-sent-{index}"));
            let bubble = user_bubble(cx).child(markdown(format!("{key}-{index}"), text, cx));
            // Copy and the time sit left of the bubble on hover, so they add no height.
            let actions = h_flex()
                .gap_1()
                .items_center()
                .flex_none()
                .opacity(0.)
                .group_hover(group.clone(), |style| style.opacity(1.))
                .children(sent.map(|label| div().text_size(synara::ui_xs_size(cx)).text_color(palette.text_muted).child(label)))
                .children(extra_actions)
                .child(copy_button(format!("{key}-copy-{index}"), "Copy message", text));
            h_flex().group(group).w_full().justify_end().items_center().gap_1().child(actions).child(div().min_w_0().max_w(relative(0.86)).child(bubble)).into_any_element()
        }
        ChatItem::Agent(text) => {
            let open_path = open_path.clone();
            let group = SharedString::from(format!("{key}-reply-{index}"));
            // Copy sits in a short row under the reply, never over the text.
            v_flex()
                .group(group.clone())
                .w_full()
                .text_color(palette.text_soft)
                .child(
                    markdown(format!("{key}-{index}"), text, cx)
                        .code_block_actions(|block, window, cx| mermaid_block::code_block_actions(block.lang(), &block.code(), window, cx))
                        .code_block_view(|block, window, cx| mermaid_block::view(block.lang(), &block.code(), window, cx))
                        .on_link_click(move |url, _, window, cx| open_path(url, window, cx)),
                )
                .child(h_flex().h(ICON_BUTTON).opacity(0.).group_hover(group, |style| style.opacity(1.)).child(copy_button(format!("{key}-copy-{index}"), "Copy reply", text)).children(extra_actions))
                .into_any_element()
        }
        ChatItem::Thought(text) => thought_block(text, cx).into_any_element(),
        ChatItem::Tool { title, kind, status, .. } => super::tool_row(SharedString::from(format!("{key}-tool-{index}")), title, kind, status, Some(open_path), cx).into_any_element(),
        ChatItem::Note(text) => crate::notice_line(text, 1, cx).into_any_element(),
        ChatItem::Checks { results, skipped } => crate::checks_line(results, skipped, cx).into_any_element(),
        ChatItem::Plan(text) | ChatItem::Compacted(text) => super::chat_card(cx)
            .px(px(12.))
            .py(px(8.))
            .gap_1()
            .child(div().text_size(synara::ui_sm_size(cx)).text_color(palette.text_muted).child(if matches!(item, ChatItem::Plan(_)) { PLAN_TITLE } else { COMPACTED_TITLE }))
            .child(markdown(format!("{key}-{index}"), text, cx))
            .into_any_element(),
        ChatItem::Cached { text, saved_at } => {
            let open_path = open_path.clone();
            let saved = agent::thread::time_label(*saved_at).unwrap_or_default();
            v_flex()
                .w_full()
                .gap_1()
                .text_color(palette.text_soft)
                .child(
                    h_flex()
                        .gap_1p5()
                        .items_center()
                        .text_size(synara::ui_sm_size(cx))
                        .text_color(palette.text_muted)
                        .child(crate::mirai_icon("clock"))
                        .child(format!("Cached answer · {saved}")),
                )
                .child(markdown(format!("{key}-{index}"), text, cx).on_link_click(move |url, _, window, cx| open_path(url, window, cx)))
                .child(h_flex().gap_1().children(extra_actions))
                .into_any_element()
        }
        ChatItem::Error(text) => super::chat_card(cx)
            .px(px(10.))
            .py(px(8.))
            .child(
                h_flex()
                    .gap_2()
                    .items_start()
                    .text_size(synara::ui_size(cx))
                    .text_color(theme.danger)
                    .child(div().pt_0p5().child(crate::mirai_icon("warning")))
                    .child(div().flex_1().min_w_0().child(text.clone())),
            )
            .into_any_element(),
    }
}

/// The agent's thinking: quiet text, paragraphs kept, nothing cut, so it reads like notes.
fn thought_block(text: &str, cx: &App) -> impl IntoElement {
    let paragraphs = text.split("\n\n").map(|paragraph| paragraph.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|paragraph| !paragraph.is_empty()).map(|paragraph| div().whitespace_normal().child(paragraph));
    v_flex()
        .w_full()
        .min_w_0()
        .gap_1p5()
        .py_0p5()
        .pl(px(24.))
        .text_size(synara::ui_size(cx))
        .line_height(px(20.))
        .text_color(theme::palette(cx).text_muted)
        .children(paragraphs)
}

fn copy_button(id: String, tooltip: &'static str, text: &str) -> Button {
    let copied = text.to_string();
    Button::new(SharedString::from(id)).ghost().with_size(ICON_BUTTON).icon(crate::mirai_icon("copy")).tooltip(tooltip).on_click(move |_, _, cx| {
        agent::sounds::play(agent::sounds::Sound::Copied);
        cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()))
    })
}
