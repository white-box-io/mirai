//! The diff modal: two texts side by side, one shared scroll, a change map strip and next/previous change keys.
//! Used for "Diff with Server", git and thread diffs, and comparing two local files.

mod strip;
mod toolbar;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{Sizable as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use office::diff_hunks::group_hunks;
use office::side_by_side::{RowKind, SideRow};
use std::ops::Range;
use std::path::PathBuf;
use theme::CODE_FONT;

use crate::MiraiWindow;
use crate::diff_hunk_actions::{HunkAction, LocalRepo};
use git_panel::hunk_patch::build_hunk_patch;
use crate::dialogs::{body_text, dialog_button, quiet_button};
use crate::drawer::{Drawer, loading_note, state_note};
use crate::change_map::{self, StripMark};
use crate::diff_items::{CONTEXT_LINES, DiffItem, diff_items, item_kind, unified_items};
use crate::diff_rows::{ROW_HEIGHT, render_row, render_unified_line};

actions!(diff_view, [NextChange, PreviousChange]);

const KEY_CONTEXT: &str = "DiffView";
const STRIP_WIDTH: Pixels = px(12.);

pub(crate) fn bind_keys(cx: &mut App) {
    cx.bind_keys(default_bindings());
}

pub(crate) fn default_bindings() -> Vec<KeyBinding> {
    vec![KeyBinding::new("alt-f5", NextChange, Some(KEY_CONTEXT)), KeyBinding::new("shift-alt-f5", PreviousChange, Some(KEY_CONTEXT))]
}

/// Opens the diff in the right drawer and focuses it for the change keys.
/// Deferred, because callers are usually inside a MiraiWindow update already.
pub(crate) fn open_diff_dialog(diff: Entity<DiffView>, title: String, window: &mut Window, cx: &mut App) {
    let (mirai, focus_handle, server_actions) = {
        let view = diff.read(cx);
        (view.mirai.clone(), view.focus_handle.clone(), view.server_actions)
    };
    let subtitle = diff.read(cx).shown_path.clone();
    let footer = server_actions.then(|| cx.new(|_| DiffFooter { diff: diff.clone() }));
    window.defer(cx, move |window, cx| {
        let mut drawer = Drawer::new(title, subtitle, diff.into(), cx);
        if let Some(footer) = footer {
            drawer = drawer.footer(footer.into());
        }
        let _ = mirai.update(cx, |mirai, cx| mirai.open_drawer(drawer, window, cx));
        window.focus(&focus_handle, cx);
    });
}

/// The drawer footer for a server diff: the backup note and the download and upload buttons.
struct DiffFooter {
    diff: Entity<DiffView>,
}

impl Render for DiffFooter {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let download_diff = self.diff.clone();
        let upload_diff = self.diff.clone();
        h_flex()
            .size_full()
            .px_4()
            .gap_2()
            .items_center()
            .child(div().flex_1().min_w_0().truncate().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(::theme::palette(cx).text_muted).child("Server copy is backed up before upload."))
            .child(dialog_button("diff-download", "Download server copy").ghost().on_click(move |_, window, cx| download_diff.update(cx, |diff, cx| diff.download_server_copy(window, cx))))
            .child(dialog_button("diff-upload", "Upload local").primary().on_click(move |_, window, cx| upload_diff.update(cx, |diff, cx| diff.upload_local(window, cx))))
    }
}

pub(crate) enum DiffState {
    Loading,
    Failed(String),
    Ready { rows: Vec<SideRow>, added: usize, removed: usize },
}

pub(crate) struct DiffView {
    path: PathBuf,
    mirai: WeakEntity<MiraiWindow>,
    state: DiffState,
    items: Vec<DiffItem>,
    shown_path: String,
    /// False for a plain before/after diff (git): no download or upload buttons.
    server_actions: bool,
    /// Every line of both files, or only the changes with a few lines around them.
    whole_file: bool,
    /// One column with minus and plus lines, instead of two side-by-side columns.
    unified: bool,
    focus_handle: FocusHandle,
    list_scroll: UniformListScrollHandle,
    marks: Vec<StripMark>,
    hunk_starts: Vec<usize>,
    last_jump: Option<usize>,
    strip_bounds: Bounds<Pixels>,
    dragging_strip: bool,
    /// Set for a HEAD against working copy diff: hunk headers then show Stage and Revert.
    local_repo: Option<LocalRepo>,
}

impl DiffView {
    pub(crate) fn new(path: PathBuf, shown_path: String, mirai: WeakEntity<MiraiWindow>, cx: &mut Context<Self>) -> Self {
        Self::build(path, DiffState::Loading, shown_path, mirai, true, false, cx)
    }

    pub(crate) fn local(rows: Vec<SideRow>, shown_path: String, mirai: WeakEntity<MiraiWindow>, cx: &mut Context<Self>) -> Self {
        let (added, removed) = office::side_by_side::count_changes(&rows);
        Self::build(PathBuf::new(), DiffState::Ready { rows, added, removed }, shown_path, mirai, false, true, cx)
    }

    fn build(path: PathBuf, state: DiffState, shown_path: String, mirai: WeakEntity<MiraiWindow>, server_actions: bool, unified: bool, cx: &mut Context<Self>) -> Self {
        let mut view = Self {
            path,
            mirai,
            state,
            items: Vec::new(),
            shown_path,
            server_actions,
            whole_file: server_actions,
            unified,
            focus_handle: cx.focus_handle(),
            list_scroll: UniformListScrollHandle::new(),
            marks: Vec::new(),
            hunk_starts: Vec::new(),
            last_jump: None,
            strip_bounds: Bounds::default(),
            dragging_strip: false,
            local_repo: None,
        };
        view.compute_change_map();
        view
    }

    pub(crate) fn focus_handle(&self) -> FocusHandle {
        self.focus_handle.clone()
    }

    pub(crate) fn enable_hunk_actions(&mut self, top: PathBuf, path: String) {
        self.local_repo = Some(LocalRepo { top, path });
    }

    fn hunk_patch(&self, hunk_index: usize) -> Option<String> {
        let repo = self.local_repo.as_ref()?;
        let DiffState::Ready { rows, .. } = &self.state else { return None };
        let hunk = group_hunks(rows, CONTEXT_LINES).into_iter().nth(hunk_index)?;
        build_hunk_patch(&repo.path, &hunk.rows)
    }

    fn confirm_revert_hunk(&mut self, hunk_index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.entity();
        window.open_dialog(cx, move |dialog, _, cx| {
            let view = view.clone();
            dialog
                .title("Revert this change?")
                .child(body_text("The change is removed from your working file. This cannot be undone.", cx))
                .footer(
                    h_flex()
                        .gap_2()
                        .justify_end()
                        .child(quiet_button("cancel-revert-hunk", "Cancel").on_click(|_, window, cx| window.close_dialog(cx)))
                        .child(dialog_button("confirm-revert-hunk", "Revert change").danger().on_click(move |_, window, cx| {
                            window.close_dialog(cx);
                            view.update(cx, |this, cx| this.apply_hunk(hunk_index, HunkAction::Revert, cx));
                        })),
                )
        });
    }

    fn apply_hunk(&mut self, hunk_index: usize, action: HunkAction, cx: &mut Context<Self>) {
        let (Some(repo), Some(patch)) = (self.local_repo.clone(), self.hunk_patch(hunk_index)) else { return };
        cx.spawn(async move |this, cx| {
            let outcome = cx
                .background_executor()
                .spawn(async move {
                    let result = match action {
                        HunkAction::Stage => git_panel::git_patch::stage_patch(&repo.top, &patch),
                        HunkAction::Revert => git_panel::git_patch::revert_patch(&repo.top, &patch),
                    };
                    result.map(|_| git_panel::git_patch::working_rows(&repo.top, &repo.path))
                })
                .await;
            let _ = this.update(cx, |this, cx| this.finish_hunk_action(outcome, cx));
        })
        .detach();
    }

    fn finish_hunk_action(&mut self, outcome: Result<Vec<SideRow>, String>, cx: &mut Context<Self>) {
        let mirai = self.mirai.clone();
        match outcome {
            Ok(rows) => {
                let (added, removed) = office::side_by_side::count_changes(&rows);
                self.set_state(DiffState::Ready { rows, added, removed }, cx);
                let _ = mirai.update(cx, |mirai, cx| mirai.git_panel.update(cx, |panel, cx| panel.refresh(cx)));
            }
            Err(message) => {
                let _ = mirai.update(cx, |mirai, cx| {
                    mirai.hub.read().notice = Some(message);
                    cx.notify();
                });
            }
        }
    }

    fn render_hunk_header(&self, text: &str, hunk_index: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = ::theme::palette(cx);
        let row = h_flex().h(ROW_HEIGHT).w_full().px_2().gap_2().items_center().bg(palette.raised).text_color(palette.text_muted).child(div().flex_1().min_w_0().truncate().child(text.to_string()));
        if self.local_repo.is_none() || self.whole_file {
            return row;
        }
        row.child(Button::new(("hunk-stage", hunk_index)).label("Stage").ghost().on_click(cx.listener(move |this, _, _, cx| this.apply_hunk(hunk_index, HunkAction::Stage, cx))))
            .child(Button::new(("hunk-revert", hunk_index)).label("Revert").ghost().on_click(cx.listener(move |this, _, window, cx| this.confirm_revert_hunk(hunk_index, window, cx))))
    }

    /// A changed row of a working-copy diff, with a "Stage line" button that shows on hover.
    fn render_stageable_row(&self, row: &SideRow, cx: &mut Context<Self>) -> AnyElement {
        let key = (row.left.as_ref().map_or(0, |line| line.number), row.right.as_ref().map_or(0, |line| line.number));
        let group = SharedString::from(format!("diff-line-{}-{}", key.0, key.1));
        let chosen = row.clone();
        div()
            .relative()
            .w_full()
            .group(group.clone())
            .child(render_row(row, cx))
            .child(
                div().absolute().top_0().right_1().h(ROW_HEIGHT).flex().items_center().invisible().group_hover(group, |style| style.visible()).child(
                    Button::new(SharedString::from(format!("stage-line-{}-{}", key.0, key.1)))
                        .ghost()
                        .xsmall()
                        .label("Stage line")
                        .tooltip("Stage only this line")
                        .on_click(cx.listener(move |this, _, _, cx| this.stage_row(&chosen, cx))),
                ),
            )
            .into_any_element()
    }

    /// Stages the added and removed lines of one row. A removed line is staged only while the index still matches
    /// HEAD, since its line number is HEAD's.
    fn stage_row(&mut self, row: &SideRow, cx: &mut Context<Self>) {
        let Some(repo) = self.local_repo.clone() else { return };
        let added: Vec<usize> = row.right.as_ref().filter(|_| matches!(row.kind, RowKind::Added | RowKind::Modified)).map(|line| line.number - 1).into_iter().collect();
        let removed: Vec<usize> = row.left.as_ref().filter(|_| matches!(row.kind, RowKind::Removed | RowKind::Modified)).map(|line| line.number - 1).into_iter().collect();
        cx.spawn(async move |this, cx| {
            let outcome = cx
                .background_executor()
                .spawn(async move {
                    if !removed.is_empty() && !git_panel::git_patch::index_matches_head(&repo.top, &repo.path) {
                        return Err("This file already has staged changes: stage the whole block instead".to_string());
                    }
                    git_panel::git_patch::stage_lines(&repo.top, &repo.path, &added, &removed)?;
                    Ok(git_panel::git_patch::working_rows(&repo.top, &repo.path))
                })
                .await;
            let _ = this.update(cx, |this, cx| this.finish_hunk_action(outcome, cx));
        })
        .detach();
    }

    fn compute_change_map(&mut self) {
        self.items = match &self.state {
            DiffState::Ready { rows, .. } if self.unified => unified_items(&diff_items(rows, self.whole_file)),
            DiffState::Ready { rows, .. } => diff_items(rows, self.whole_file),
            _ => Vec::new(),
        };
        let kinds: Vec<RowKind> = self.items.iter().map(item_kind).collect();
        self.marks = change_map::strip_marks(&kinds);
        self.hunk_starts = change_map::hunk_starts(&kinds);
        self.last_jump = None;
    }

    pub(crate) fn set_state(&mut self, state: DiffState, cx: &mut Context<Self>) {
        self.state = state;
        self.compute_change_map();
        cx.notify();
    }

    fn row_count(&self) -> usize {
        self.items.len()
    }

    fn content_height(&self) -> f32 {
        self.row_count() as f32 * f32::from(ROW_HEIGHT)
    }

    fn viewport_height(&self) -> f32 {
        f32::from(self.list_scroll.0.borrow().base_handle.bounds().size.height)
    }

    fn scroll_top(&self) -> f32 {
        -f32::from(self.list_scroll.0.borrow().base_handle.offset().y)
    }

    fn set_scroll_top(&mut self, scroll_top: f32, cx: &mut Context<Self>) {
        let base_handle = self.list_scroll.0.borrow().base_handle.clone();
        base_handle.set_offset(point(base_handle.offset().x, px(-scroll_top)));
        cx.notify();
    }

    fn scroll_to_strip_y(&mut self, window_y: Pixels, cx: &mut Context<Self>) {
        let strip = self.strip_bounds;
        if strip.size.height <= px(0.) {
            return;
        }
        let click_fraction = f32::from(window_y - strip.top()) / f32::from(strip.size.height);
        let scroll_top = change_map::scroll_top_for_click(click_fraction, self.viewport_height(), self.content_height());
        self.set_scroll_top(scroll_top, cx);
    }

    fn jump_to_change(&mut self, forward: bool, cx: &mut Context<Self>) {
        let row_height = f32::from(ROW_HEIGHT);
        let top_row = (self.scroll_top() / row_height) as usize;
        let visible_rows = (self.viewport_height() / row_height) as usize;
        let from_row = change_map::reference_row(self.last_jump, top_row, visible_rows);
        let target = if forward { change_map::next_hunk(&self.hunk_starts, from_row) } else { change_map::previous_hunk(&self.hunk_starts, from_row) };
        let Some(row) = target else { return };
        self.last_jump = Some(row);
        self.list_scroll.scroll_to_item_strict(row, ScrollStrategy::Center);
        cx.notify();
    }

    fn toggle_whole_file(&mut self, cx: &mut Context<Self>) {
        self.whole_file = !self.whole_file;
        self.compute_change_map();
        cx.notify();
    }

    fn toggle_unified(&mut self, cx: &mut Context<Self>) {
        self.unified = !self.unified;
        self.compute_change_map();
        cx.notify();
    }

    fn download_server_copy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let path = self.path.clone();
        let _ = self.mirai.update(cx, |mirai, cx| {
            mirai.close_drawer(cx);
            mirai.download_from_server(path, window, cx)
        });
    }

    fn upload_local(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let path = self.path.clone();
        let _ = self.mirai.update(cx, |mirai, cx| {
            mirai.close_drawer(cx);
            mirai.confirm_upload_file(path, window, cx)
        });
    }

    /// "current / total" for the change the last jump landed on.
    fn change_position_label(&self) -> String {
        let current = self.last_jump.and_then(|row| self.hunk_starts.iter().position(|start| *start == row)).map_or(0, |index| index + 1);
        format!("{current} / {}", self.hunk_starts.len())
    }

    fn render_items(&self, range: Range<usize>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut elements = Vec::new();
        for item in range.filter_map(|index| self.items.get(index)) {
            elements.push(match item {
                DiffItem::Header { text, hunk_index } => self.render_hunk_header(text, *hunk_index, cx).into_any_element(),
                DiffItem::Row(row) if self.local_repo.is_some() && !self.whole_file && row.kind != RowKind::Same => self.render_stageable_row(row, cx),
                DiffItem::Row(row) => render_row(row, cx).into_any_element(),
                DiffItem::Unified { kind, old_number, new_number, text, parts } => render_unified_line(*kind, *old_number, *new_number, text, parts, cx).into_any_element(),
            });
        }
        elements
    }

    fn render_ready(&self, added: usize, removed: usize, count: usize, cx: &mut Context<Self>) -> AnyElement {
        let list = uniform_list("diff-rows", self.items.len(), cx.processor(move |this, range, _, cx| this.render_items(range, cx)))
            .track_scroll(&self.list_scroll)
        .flex_1()
        .min_w_0()
        .h_full();
        let diff_area = h_flex().flex_1().min_h_0().border_1().border_color(::theme::palette(cx).line).rounded(ui::kit::tokens::radius_lg()).overflow_hidden().font_family(CODE_FONT).text_size(px(theme::CODE_FONT_SIZE)).child(list).child(self.render_change_map(cx));
        v_flex()
            .size_full()
            .child(self.render_toolbar(added, removed, cx))
            .when(added == 0 && removed == 0, |column| column.child(self.render_match_banner(count, cx)))
            .when(!self.unified, |column| column.child(self.render_headings(cx)))
            .child(diff_area)
            .into_any_element()
    }
}

impl Render for DiffView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = match &self.state {
            DiffState::Loading => loading_note("Downloading the server copy\u{2026}", cx).size_full().into_any_element(),
            DiffState::Failed(message) => {
                let close = dialog_button("diff-failed-close", "Close").outline().on_click(cx.listener(|this, _, _, cx| {
                    let _ = this.mirai.update(cx, |mirai, cx| mirai.close_drawer(cx));
                }));
                state_note("warning", format!("Could not compare: {message}"), Some(close.into_any_element()), cx).size_full().into_any_element()
            }
            DiffState::Ready { rows, added, removed } => {
                let (added, removed, count) = (*added, *removed, rows.len());
                self.render_ready(added, removed, count, cx)
            }
        };
        div()
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(|this, _: &NextChange, _, cx| this.jump_to_change(true, cx)))
            .on_action(cx.listener(|this, _: &PreviousChange, _, cx| this.jump_to_change(false, cx)))
            .size_full()
            .p_4()
            .child(body)
    }
}

