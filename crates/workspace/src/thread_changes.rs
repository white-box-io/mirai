//! The Changes view of a thread: one card per file with its diff, and putting files back.

use agent::changes::{DiffLineKind, FileChange};
use agent::thread::ThreadState;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::ThreadSnapshot;
use crate::{MiraiWindow, muted_row};

/// A second click on Revert must come within this time, else the first click is forgotten.
const REVERT_CONFIRM_SECONDS: u64 = 4;
/// Diff lines a card shows at first, and all cards together, so a large thread stays quick to draw.
const LINES_PER_CARD: usize = 80;
const LINES_IN_VIEW: usize = 800;
const MORE_LINES: usize = 200;

/// The first line count of each card: up to `LINES_PER_CARD`, until `LINES_IN_VIEW` is used up.
fn first_line_counts(totals: impl Iterator<Item = usize>) -> Vec<usize> {
    let mut left = LINES_IN_VIEW;
    totals
        .map(|total| {
            let shown = total.min(LINES_PER_CARD).min(left);
            left -= shown;
            shown
        })
        .collect()
}

pub(super) fn line_counts(added: usize, removed: usize, cx: &App) -> Div {
    let palette = ::theme::palette(cx);
    h_flex()
        .flex_none()
        .gap(px(8.))
        .font_family(cx.theme().mono_font_family.clone())
        .text_size(ui::synara::ui_sm_size(cx))
        .child(div().text_color(palette.green).child(format!("+{added}")))
        .child(div().text_color(palette.red).child(format!("−{removed}")))
}

/// One 20 px diff line: sign, then the text. `truncated` keeps it on one line.
pub(super) fn diff_line(kind: &DiffLineKind, text: &str, truncated: bool, cx: &App) -> Div {
    let palette = ::theme::palette(cx);
    let (sign, sign_color, text_color, fill) = match kind {
        DiffLineKind::Added => ("+", palette.green, palette.text_soft, Some(palette.added_fill)),
        DiffLineKind::Removed => ("−", palette.red, palette.text_muted, Some(palette.removed_fill)),
        DiffLineKind::Context => (" ", palette.text_muted, palette.text_soft, None),
        DiffLineKind::Hunk => ("@", palette.text_muted, palette.text_muted, None),
    };
    h_flex()
        .w_full()
        .min_h(px(20.))
        .px(px(10.))
        .items_start()
        .when_some(fill, |line, fill| line.bg(fill))
        .child(div().flex_none().w(px(14.)).text_color(sign_color).child(sign))
        .child(div().flex_1().min_w_0().text_color(text_color).when(truncated, |content| content.truncate()).child(text.to_string()))
}

impl MiraiWindow {
    pub(super) fn render_changes(&self, thread: &ThreadSnapshot, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let back = Button::new("changes-back").ghost().small().icon(ui::mirai_icon("chevron-left")).label("Back to chat").on_click(cx.listener(|this, _, _, cx| {
            this.show_changes = false;
            cx.notify();
        }));
        let live = (thread.state == ThreadState::Running).then(|| div().text_size(ui::synara::ui_sm_size(cx)).text_color(cx.theme().muted_foreground).child("Live: updates while the worker writes"));
        let mut column = v_flex().w_full().px(px(18.)).py(px(12.)).gap(px(12.)).child(h_flex().gap_2().items_center().child(back).children(live));
        if thread.changes.is_empty() {
            column = column.child(muted_row("No file changes yet.", cx));
        }
        let first_counts = first_line_counts(thread.changes.iter().map(|change| change.lines.len()));
        for (change, first_count) in thread.changes.iter().zip(first_counts) {
            column = column.child(self.render_change_card(change, first_count, thread, cx));
        }
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(div().id("thread-changes").size_full().overflow_y_scroll().track_scroll(&self.changes_scroll).child(column))
            .vertical_scrollbar(&self.changes_scroll)
    }

    fn render_change_card(&self, change: &FileChange, first_count: usize, thread: &ThreadSnapshot, cx: &mut Context<Self>) -> Div {
        let palette = ::theme::palette(cx);
        let mut lines = v_flex().w_full().py_1().border_t_1().border_color(palette.line).font_family(cx.theme().mono_font_family.clone()).text_size(ui::synara::ui_sm_size(cx)).line_height(px(20.));
        let shown_key = format!("{}:{}", thread.id, change.path);
        let shown = self.change_lines_shown.get(&shown_key).copied().unwrap_or(first_count);
        for (kind, text) in change.lines.iter().take(shown) {
            lines = lines.child(diff_line(kind, text, false, cx));
        }
        let hidden = change.lines.len().saturating_sub(shown);
        let more = (hidden > 0).then(|| self.render_more_lines(shown_key, shown, hidden, cx));
        let confirming = self.pending_revert.as_deref() == Some(change.path.as_str());
        let (path, thread_id) = (change.path.clone(), thread.id.clone());
        let revert = Button::new(SharedString::from(format!("revert-{}", change.path)))
            .ghost()
            .small()
            .label(if confirming { "Click again to revert" } else { "Revert" })
            .tooltip("Put this file back as it was before the thread (git checkpoint, else the last commit)")
            .on_click(cx.listener(move |this, _, _, cx| this.revert_file(path.clone(), thread_id.clone(), cx)));
        let open_in_zed = Button::new(SharedString::from(format!("zed-{}", change.path))).ghost().small().label("Open in Zed").on_click({
            let path = change.path.clone();
            let hub = self.hub.clone();
            move |_, _, _| {
                if let Err(error) = zed_bridge::open_in_zed(&path) {
                    hub.read().notice.replace(format!("could not open Zed: {error}"));
                }
            }
        });
        let name = div()
            .id(SharedString::from(format!("change-path-{}", change.path)))
            .flex_1()
            .min_w_0()
            .truncate()
            .cursor_pointer()
            .hover(|style| style.underline())
            .child(hub::relative_path(&change.path, &thread.cwd))
            .on_click({
                let path = change.path.clone();
                cx.listener(move |this, _, window, cx| this.open_reference(&path, window, cx))
            });
        let from_disk = change.from_disk.then(|| {
            div()
                .id(SharedString::from(format!("disk-{}", change.path)))
                .flex_none()
                .text_color(palette.text_muted)
                .child("from disk")
                .tooltip(|window, cx| gpui_kit::component::tooltip::Tooltip::new("Read from the file: git diff when the file is in git, else the whole file").build(window, cx))
        });
        let head = h_flex()
            .h(px(32.))
            .px(px(10.))
            .gap(px(8.))
            .items_center()
            .text_size(ui::synara::ui_size(cx))
            .text_color(palette.text_soft)
            .child(ui::mirai_icon("file-code").text_color(palette.text_muted))
            .child(name)
            .children(from_disk)
            .child(line_counts(change.added, change.removed, cx))
            .child(revert)
            .child(open_in_zed);
        ui::chat_card(cx).child(head).child(lines).children(more)
    }

    fn render_more_lines(&self, shown_key: String, shown: usize, hidden: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let label = if hidden > MORE_LINES { format!("Show {MORE_LINES} more of {hidden} lines") } else { format!("Show {hidden} more lines") };
        let button = Button::new(SharedString::from(format!("more-lines-{shown_key}"))).ghost().small().label(label).on_click(cx.listener(move |this, _, _, cx| {
            this.change_lines_shown.insert(shown_key.clone(), shown + MORE_LINES);
            cx.notify();
        }));
        h_flex().w_full().p(px(4.)).border_t_1().border_color(::theme::palette(cx).line).child(button)
    }

    /// True on the second click for the same `key`; the first one only arms it.
    fn revert_confirmed(&mut self, key: String, cx: &mut Context<Self>) -> bool {
        if self.pending_revert.as_deref() != Some(key.as_str()) {
            self.pending_revert = Some(key.clone());
            self.forget_revert_after_delay(key, cx);
            cx.notify();
            return false;
        }
        self.pending_revert = None;
        cx.notify();
        true
    }

    /// First click arms, second click writes the old text back (or deletes a file the thread created).
    fn revert_file(&mut self, path: String, thread_id: String, cx: &mut Context<Self>) {
        if self.revert_confirmed(path.clone(), cx) {
            self.revert_in_background(vec![path], thread_id, cx);
        }
    }

    /// The same two clicks for every file of the edit card.
    pub(super) fn revert_all_files(&mut self, paths: Vec<String>, thread_id: String, cx: &mut Context<Self>) {
        if self.revert_confirmed(revert_all_key(&thread_id), cx) {
            self.revert_in_background(paths, thread_id, cx);
        }
    }

    fn revert_in_background(&mut self, paths: Vec<String>, thread_id: String, cx: &mut Context<Self>) {
        let working = cx.background_spawn(async move {
            let outcomes: Vec<String> = paths.iter().map(|path| revert_outcome(std::path::Path::new(path), &thread_id)).collect();
            outcomes.join(" · ")
        });
        cx.spawn(async move |this, cx| {
            let outcome = working.await;
            this.update(cx, |this, cx| {
                this.hub.read().notice = Some(outcome);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn forget_revert_after_delay(&self, key: String, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_secs(REVERT_CONFIRM_SECONDS)).await;
            this.update(cx, |this, cx| {
                if this.pending_revert.as_deref() == Some(key.as_str()) {
                    this.pending_revert = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }
}

pub(super) fn revert_all_key(thread_id: &str) -> String {
    format!("all:{thread_id}")
}

/// Runs git and writes the file: call it off the UI thread.
fn revert_file_on_disk(file: &std::path::Path, thread_id: &str) -> Result<&'static str, String> {
    let before = office::git_checkpoints::text_before_thread(file, thread_id).or_else(|| office::git_checkpoints::text_at_head(file));
    match before {
        None => Err("not in a git repository, so there is no earlier copy".to_string()),
        Some(text) if text.is_empty() => std::fs::remove_file(file).map(|_| "removed (the thread created it)").map_err(|error| error.to_string()),
        Some(text) => std::fs::write(file, text).map(|_| "reverted").map_err(|error| error.to_string()),
    }
}

fn revert_outcome(file: &std::path::Path, thread_id: &str) -> String {
    let name = file.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    match revert_file_on_disk(file, thread_id) {
        Ok(done) => format!("{name}: {done}"),
        Err(error) => format!("could not revert {name}: {error}"),
    }
}

#[cfg(test)]
mod tests {
    use super::first_line_counts;

    #[::core::prelude::v1::test]
    fn cards_are_capped_one_by_one_and_together() {
        assert_eq!(first_line_counts([10, 500].into_iter()), vec![10, 80]);
        let many = first_line_counts([80; 12].into_iter());
        assert_eq!(many.iter().sum::<usize>(), 800);
        assert_eq!(many[11], 0);
    }
}
