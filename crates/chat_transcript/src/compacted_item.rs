//! A folded block in the chat, closed until you open it: the handoff summary of a compacted thread, or the plan of a routed task.

use gpui_kit::component::text::TextView;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::*;

use super::{ChatList, ChatListOf};

impl ChatList {
    /// Keys of these groups count down from the top, so they never meet the step groups' keys (item positions).
    pub(super) fn render_folded<V: 'static>(&self, title: &str, summary: &str, index: usize, row: usize, thread_id: &str, of: ChatListOf<V>, cx: &mut Context<V>) -> AnyElement {
        let theme = cx.theme().clone();
        let key = usize::MAX - index;
        let open = self.open_groups.contains(&(thread_id.to_string(), key));
        let header = h_flex()
            .id(SharedString::from(format!("{}-folded-{thread_id}-{index}", self.id_prefix)))
            .gap_1p5()
            .items_center()
            .cursor_pointer()
            .text_size(ui::kit::scale::TypeStyle::Body.size(cx))
            .text_color(theme.muted_foreground)
            .hover(|style| style.text_color(theme.foreground))
            .child(ui::mirai_icon(if open { "chevron-down" } else { "chevron-right" }))
            .child(div().min_w_0().truncate().child(title.to_string()))
            .on_click(cx.listener(move |view, _, _, cx| {
                of(view).toggle_group(key, row);
                cx.notify();
            }));
        let mut group = v_flex().w_full().gap_1().child(header);
        if open {
            let text = TextView::markdown(SharedString::from(format!("{thread_id}-folded-{index}")), summary.to_string()).selectable(true).text_size(ui::synara::ui_size(cx));
            group = group.child(div().px_3().py_2().rounded(ui::kit::tokens::radius_lg()).border_1().border_color(theme.border).child(text));
        }
        group.into_any_element()
    }
}
