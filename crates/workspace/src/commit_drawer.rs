//! The commit flow from the context strip: a right drawer with the changed files, a message box and Commit / Commit & push.

use std::collections::HashSet;

use git_panel::{ChangedEntry, GitPanel, GitPanelEvent, status_badge_for};
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Textarea, TextareaState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{Disableable as _, h_flex, v_flex};
use gpui_kit::*;

use crate::MiraiWindow;
use crate::dialogs::dialog_button;
use crate::drawer::{Drawer, list_row, state_note};
use crate::git_ai;
const MESSAGE_ROWS: usize = 4;

struct CommitView {
    panel: Entity<GitPanel>,
    entries: Vec<ChangedEntry>,
    unchecked: HashSet<String>,
    message: Entity<TextareaState>,
    files_scroll: ScrollHandle,
    writing: bool,
    write_task: Option<Task<()>>,
    _panel_subscription: Subscription,
}

impl CommitView {
    fn new(panel: Entity<GitPanel>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let entries = panel.read(cx).changed_entries(cx);
        let message = cx.new(|cx| TextareaState::new(window, cx).rows(MESSAGE_ROWS).placeholder("Commit message (first line is the summary)"));
        let panel_subscription = cx.observe(&panel, |this, panel, cx| {
            this.entries = panel.read(cx).changed_entries(cx);
            cx.notify();
        });
        Self { panel, entries, unchecked: HashSet::new(), message, files_scroll: ScrollHandle::new(), writing: false, write_task: None, _panel_subscription: panel_subscription }
    }

    fn checked_paths(&self) -> Vec<String> {
        self.entries.iter().filter(|entry| !self.unchecked.contains(&entry.path)).map(|entry| entry.path.clone()).collect()
    }

    fn toggle(&mut self, path: &str, cx: &mut Context<Self>) {
        if !self.unchecked.remove(path) {
            self.unchecked.insert(path.to_string());
        }
        cx.notify();
    }

    fn toggle_all(&mut self, cx: &mut Context<Self>) {
        if self.unchecked.is_empty() {
            self.unchecked = self.entries.iter().map(|entry| entry.path.clone()).collect();
        } else {
            self.unchecked.clear();
        }
        cx.notify();
    }

    fn show_diff(&mut self, path: &str, cx: &mut Context<Self>) {
        self.panel.update(cx, |panel, cx| panel.show_diff_for(path, cx));
    }

    fn commit(&mut self, push: bool, window: &mut Window, cx: &mut Context<Self>) {
        let paths = self.checked_paths();
        let message = self.message.read(cx).value().to_string();
        self.panel.update(cx, |panel, cx| panel.commit_selected(paths, message, push, window, cx));
    }

    fn tell(&self, text: &str, cx: &mut Context<Self>) {
        let text = text.to_string();
        self.panel.update(cx, |_, cx| cx.emit(GitPanelEvent::Notice(text)));
    }

    fn write_with_ai(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.writing {
            return;
        }
        let paths = self.checked_paths();
        let Some(top) = self.panel.read(cx).repo_top() else { return };
        if paths.is_empty() {
            self.tell("Tick at least one file first", cx);
            return;
        }
        self.writing = true;
        cx.notify();
        self.write_task = Some(cx.spawn_in(window, async move |this, cx| {
            let reply = cx.background_executor().spawn(async move { git_ai::commit_message(&top, &paths) }).await;
            let _ = this.update_in(cx, |this, window, cx| this.apply_written_message(reply, window, cx));
        }));
    }

    fn apply_written_message(&mut self, reply: Result<String, String>, window: &mut Window, cx: &mut Context<Self>) {
        self.writing = false;
        match reply {
            Ok(message) => self.message.update(cx, |message_box, cx| message_box.set_value(message, window, cx)),
            Err(error) => self.tell(&format!("AI commit message failed: {error}"), cx),
        }
        cx.notify();
    }

    fn render_message_header(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = ::theme::palette(cx);
        let writing = self.writing;
        h_flex()
            .gap_2()
            .items_center()
            .child(div().flex_1().min_w_0().truncate().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text_muted).child("Message"))
            .children(writing.then(|| ui::spinner(palette.text_muted)))
            .child(
                dialog_button("commit-write-ai", "")
                    .ghost()
                    .icon(ui::mirai_icon("pencil"))
                    .label(if writing { "Writing\u{2026}" } else { "Write with AI" })
                    .tooltip("Draft the message from the ticked files")
                    .disabled(writing)
                    .on_click(cx.listener(|this, _, window, cx| this.write_with_ai(window, cx))),
            )
    }

    fn can_commit(&self, cx: &App) -> bool {
        !self.checked_paths().is_empty() && !self.panel.read(cx).is_busy()
    }

    fn render_row(&self, index: usize, entry: &ChangedEntry, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = ::theme::palette(cx);
        let path = entry.path.clone();
        let (name, folder) = match entry.path.rsplit_once('/') {
            Some((folder, name)) => (name.to_string(), folder.to_string()),
            None => (entry.path.clone(), String::new()),
        };
        let path_for_check = path.clone();
        list_row(("commit-row", index), false, cx)
            .child(Checkbox::new(("commit-check", index)).checked(!self.unchecked.contains(&entry.path)).on_click(cx.listener(move |this, _, _, cx| this.toggle(&path_for_check, cx))))
            .child(status_badge_for(entry))
            .child(div().flex_none().max_w_2_3().truncate().text_color(palette.text).child(name))
            .child(div().flex_1().min_w_0().truncate().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text_muted).child(folder))
            .on_click(cx.listener(move |this, _, _, cx| this.show_diff(&path, cx)))
    }
}

impl Render for CommitView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = ::theme::palette(cx);
        let message_header = self.render_message_header(cx);
        let checked_count = self.checked_paths().len();
        let all_checked = self.unchecked.is_empty();
        let rows: Vec<AnyElement> = self.entries.iter().enumerate().map(|(index, entry)| self.render_row(index, entry, cx).into_any_element()).collect();
        let heading = h_flex()
            .h(px(38.))
            .flex_none()
            .px(px(14.))
            .gap_2()
            .items_center()
            .child(Checkbox::new("commit-check-all").checked(all_checked).indeterminate(!all_checked && checked_count > 0).on_click(cx.listener(|this, _, _, cx| this.toggle_all(cx))))
            .child(div().flex_1().min_w_0().truncate().text_size(ui::kit::tokens::text_ui(cx)).font_weight(FontWeight::MEDIUM).text_color(palette.text).child(format!("{checked_count} of {} files", self.entries.len())));
        let list = if rows.is_empty() {
            let refresh = dialog_button("commit-refresh", "Refresh").outline().on_click(cx.listener(|this, _, _, cx| this.panel.update(cx, |panel, cx| panel.refresh(cx))));
            state_note("check-circle", "No changes to commit", Some(refresh.into_any_element()), cx).size_full().into_any_element()
        } else {
            v_flex().id("commit-files").size_full().px(px(6.)).py(px(4.)).overflow_y_scroll().track_scroll(&self.files_scroll).children(rows).into_any_element()
        };
        v_flex()
            .size_full()
            .child(heading)
            .child(div().relative().flex_1().min_h_0().border_t_1().border_color(palette.line).child(list).vertical_scrollbar(&self.files_scroll))
            .child(v_flex().flex_none().p_3().gap_2().border_t_1().border_color(palette.line).child(message_header).child(Textarea::new(&self.message)))
    }
}

struct CommitFooter {
    view: Entity<CommitView>,
    _view_subscription: Subscription,
}

impl Render for CommitFooter {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let can_commit = self.view.read(cx).can_commit(cx);
        let commit_view = self.view.clone();
        let push_view = self.view.clone();
        h_flex()
            .size_full()
            .px_4()
            .gap_2()
            .items_center()
            .justify_end()
            .child(dialog_button("commit-only", "Commit").outline().disabled(!can_commit).on_click(move |_, window, cx| commit_view.update(cx, |view, cx| view.commit(false, window, cx))))
            .child(dialog_button("commit-and-push", "Commit & push").primary().disabled(!can_commit).on_click(move |_, window, cx| push_view.update(cx, |view, cx| view.commit(true, window, cx))))
    }
}

impl MiraiWindow {
    pub(crate) fn open_commit_drawer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let panel = self.git_panel.clone();
        panel.update(cx, |panel, cx| panel.refresh(cx));
        let view = cx.new(|cx| CommitView::new(panel, window, cx));
        let footer = cx.new(|cx| CommitFooter { view: view.clone(), _view_subscription: cx.observe(&view, |_, _, cx| cx.notify()) });
        let subtitle = self.git_branch.clone().unwrap_or_default();
        let drawer = Drawer::new("Commit changes".into(), subtitle, view.into(), cx).footer(footer.into());
        self.open_drawer(drawer, window, cx);
    }
}
