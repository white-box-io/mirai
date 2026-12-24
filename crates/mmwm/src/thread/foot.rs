//! The quiet line under an answer: its steps (a click opens them), how long it took and what it changed, then
//! Copy, Branch and Go back.

use gpui_kit::component::h_flex;
use gpui_kit::*;
use hub::HubCall;

use super::row_data::FootData;
use crate::MmwmWindow;
use crate::kit::{Sound, icon_button, play, plural};
use crate::look;
use crate::window::nav::Page;

const ICON_SIZE: f32 = 24.;

impl MmwmWindow {
    pub(super) fn render_foot(&self, thread_id: &str, row: usize, index: usize, text: String, foot: FootData, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let muted = look::muted(cx);
        let steps = foot.steps.map(|(key, count)| self.steps_toggle(thread_id, row, key, count, cx));
        let took = foot.took.map(|took| look::number(took, muted, cx));
        let changed = foot.changed.map(|(files, added, removed)| self.changed_link(thread_id, files, added, removed, cx));
        let copy = icon_button(("mmwm-copy", index), "copy", "Copy", ICON_SIZE, cx).on_click(move |_, _, cx| {
            play(Sound::Copied);
            cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
        });
        let branch_from = thread_id.to_string();
        let branch = icon_button(("mmwm-branch", index), "branch", "New thread from here", ICON_SIZE, cx)
            .on_click(cx.listener(move |this, _, window, cx| this.branch_from(branch_from.clone(), index, window, cx)));
        let restore_thread = thread_id.to_string();
        let restore = foot.restore_to.map(|turn| {
            icon_button(("mmwm-go-back", index), "undo", "Go back: files as before this message", ICON_SIZE, cx)
                .on_click(cx.listener(move |this, _, _, cx| this.open_restore(restore_thread.clone(), turn, cx)))
        });
        h_flex().h(px(32.)).mb(px(8.)).gap(px(12.)).items_center().children(steps).children(took).children(changed).child(div().flex_1()).child(h_flex().child(copy).child(branch).children(restore))
    }

    fn steps_toggle(&self, thread_id: &str, row: usize, key: usize, count: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let open = self.steps_open(thread_id, key);
        let thread_id = thread_id.to_string();
        let ink = look::ink(cx);
        h_flex()
            .id(SharedString::from(format!("mmwm-steps-toggle-{key}")))
            .gap(px(4.))
            .items_center()
            .cursor_pointer()
            .hover(move |style| style.text_color(ink))
            .child(look::number(plural(count, "step"), look::muted(cx), cx))
            .child(ui::mirai_icon(if open { "chevron-down" } else { "chevron-right" }).size(px(11.)).text_color(look::muted(cx)))
            .on_click(cx.listener(move |this, _, _, cx| {
                // The steps are the row above; this one turns its arrow.
                this.timeline.remeasure(row);
                this.open_steps_of(&thread_id, key, !open, row.saturating_sub(1), cx);
            }))
    }

    fn changed_link(&self, thread_id: &str, files: usize, added: usize, removed: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let thread_id = thread_id.to_string();
        h_flex()
            .id("mmwm-foot-changes")
            .gap(px(8.))
            .items_center()
            .cursor_pointer()
            .child(look::number(plural(files, "file"), look::muted(cx), cx))
            .child(look::plus_minus(added, removed, cx))
            .on_click(cx.listener(move |this, _, window, cx| {
                play(Sound::Select);
                this.go_to(Page::Review(thread_id.clone()), window, cx);
            }))
    }

    fn branch_from(&mut self, thread_id: String, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        play(Sound::NewThread);
        let hub = self.hub.clone();
        cx.spawn_in(window, async move |this, cx| {
            let Ok(answer) = hub.call(HubCall::ThreadBranch { thread_id, upto_item: index }).await else { return };
            let _ = this.update_in(cx, |this, window, cx| match (answer["threadId"].as_str(), answer["error"].as_str()) {
                (Some(new_thread), _) => this.open_thread(new_thread.to_string(), window, cx),
                (None, Some(problem)) => this.show_notice(problem),
                _ => {}
            });
        })
        .detach();
    }
}
