//! The diff modal: two texts side by side, one shared scroll, a change map strip and next/previous change keys.
//! Used for "Diff with Server", git and thread diffs, and comparing two local files.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, WindowExt as _, h_flex, v_flex};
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
use crate::drawer::Drawer;
use crate::change_map::{self, StripMark};
use crate::diff_items::{CONTEXT_LINES, DiffItem, diff_items, item_kind, unified_items};
use crate::diff_rows::{ROW_HEIGHT, render_row, render_unified_line};

actions!(diff_view, [NextChange, PreviousChange]);

const KEY_CONTEXT: &str = "DiffView";
const STRIP_WIDTH: Pixels = px(12.);
const MIN_MARK_HEIGHT: Pixels = px(2.);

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
            .child(div().flex_1().min_w_0().truncate().text_xs().text_color(cx.theme().muted_foreground).child("Server copy is backed up before upload."))
            .child(Button::new("diff-download").label("Download server copy").ghost().on_click(move |_, window, cx| download_diff.update(cx, |diff, cx| diff.download_server_copy(window, cx))))
            .child(Button::new("diff-upload").label("Upload local").primary().on_click(move |_, window, cx| upload_diff.update(cx, |diff, cx| diff.upload_local(window, cx))))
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
                .child(div().text_sm().text_color(cx.theme().muted_foreground).child("The change is removed from your working file. This cannot be undone."))
                .footer(
                    h_flex()
                        .gap_2()
                        .justify_end()
                        .child(Button::new("cancel-revert-hunk").label("Cancel").on_click(|_, window, cx| window.close_dialog(cx)))
                        .child(Button::new("confirm-revert-hunk").danger().label("Revert").on_click(move |_, window, cx| {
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
        let theme = cx.theme();
        let row = h_flex().h(ROW_HEIGHT).w_full().px_2().gap_2().items_center().bg(theme.muted).text_color(theme.muted_foreground).child(div().flex_1().min_w_0().truncate().child(text.to_string()));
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

    fn render_match_banner(&self, line_count: usize, cx: &App) -> impl IntoElement + use<> {
        let theme = cx.theme();
        h_flex()
            .gap_2()
            .items_center()
            .p_2()
            .mb_2()
            .border_1()
            .border_color(theme.success)
            .bg(theme.success.opacity(0.1))
            .child(ui::mirai_icon("check").text_color(theme.success))
            .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(if self.server_actions { "Matches the server" } else { "No differences" }))
            .child(div().flex_1().min_w_0().truncate().text_xs().text_color(theme.muted_foreground).child(format!("{} \u{b7} {line_count} lines", self.shown_path)))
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

    fn render_toolbar(&self, added: usize, removed: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        h_flex()
            .gap_3()
            .items_center()
            .pb_2()
            .child(div().text_sm().text_color(theme.success).child(format!("+{added}")))
            .child(div().text_sm().text_color(theme.danger).child(format!("\u{2212}{removed}")))
            .child(div().text_sm().text_color(theme.muted_foreground).child(self.change_position_label()))
            .child(Button::new("diff-previous").icon(ui::mirai_icon("chevron-up")).ghost().tooltip("Previous change (Shift+Alt+F5)").on_click(cx.listener(|this, _, _, cx| this.jump_to_change(false, cx))))
            .child(Button::new("diff-next").icon(ui::mirai_icon("chevron-down")).ghost().tooltip("Next change (Alt+F5)").on_click(cx.listener(|this, _, _, cx| this.jump_to_change(true, cx))))
            .child(div().flex_1())
            .child(Button::new("diff-unified").label(if self.unified { "Split" } else { "Unified" }).ghost().on_click(cx.listener(|this, _, _, cx| this.toggle_unified(cx))))
            .child(Button::new("diff-whole-file").label(if self.whole_file { "Changes only" } else { "Whole file" }).ghost().on_click(cx.listener(|this, _, _, cx| this.toggle_whole_file(cx))))
    }

    fn render_headings(&self, cx: &App) -> impl IntoElement + use<> {
        let theme = cx.theme();
        h_flex()
            .h(ROW_HEIGHT)
            .border_b_1()
            .border_color(theme.border)
            .text_xs()
            .text_color(theme.muted_foreground)
            .child(div().flex_1().min_w_0().px_2().child(if self.server_actions { "Server" } else { "Before" }))
            .child(div().flex_1().min_w_0().px_2().border_l_1().border_color(theme.border).child(if self.server_actions { "Local" } else { "After" }))
            .child(div().w(STRIP_WIDTH).flex_none())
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

    /// Thin strip beside the list: a mark per run of changed rows, a box for what the list shows now.
    fn render_change_map(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let track = theme.muted.opacity(0.3);
        let viewport_color = theme.foreground.opacity(0.2);
        let (added, modified, removed) = (theme.success, theme.warning, theme.danger);
        let marks = self.marks.clone();
        let content_height = self.content_height();
        let scroll = self.list_scroll.clone();
        let view = cx.entity();
        let strip = canvas(
            |_, _, _| {},
            move |bounds, _, window, cx| {
                view.update(cx, |this, _| this.strip_bounds = bounds);
                window.paint_quad(fill(bounds, track));
                let strip_height = bounds.size.height;
                for mark in &marks {
                    let color = match mark.kind {
                        RowKind::Added => added,
                        RowKind::Removed => removed,
                        _ => modified,
                    };
                    let mark_size = size(bounds.size.width, (strip_height * mark.height).max(MIN_MARK_HEIGHT));
                    window.paint_quad(fill(Bounds::new(point(bounds.left(), bounds.top() + strip_height * mark.top), mark_size), color));
                }
                let base_handle = scroll.0.borrow().base_handle.clone();
                let (box_top, box_height) = change_map::viewport_box(-f32::from(base_handle.offset().y), f32::from(base_handle.bounds().size.height), content_height);
                let box_size = size(bounds.size.width, strip_height * box_height);
                window.paint_quad(fill(Bounds::new(point(bounds.left(), bounds.top() + strip_height * box_top), box_size), viewport_color));
                listen_for_strip_drag(view, window);
            },
        )
        .absolute()
        .size_full();
        div()
            .relative()
            .w(STRIP_WIDTH)
            .h_full()
            .flex_none()
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    this.dragging_strip = true;
                    this.scroll_to_strip_y(event.position.y, cx);
                }),
            )
            .child(strip)
    }

    fn render_ready(&self, added: usize, removed: usize, count: usize, cx: &mut Context<Self>) -> AnyElement {
        let list = uniform_list("diff-rows", self.items.len(), cx.processor(move |this, range, _, cx| this.render_items(range, cx)))
            .track_scroll(&self.list_scroll)
        .flex_1()
        .min_w_0()
        .h_full();
        let diff_area = h_flex().flex_1().min_h_0().border_1().border_color(cx.theme().border).font_family(CODE_FONT).text_size(px(theme::CODE_FONT_SIZE)).child(list).child(self.render_change_map(cx));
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
            DiffState::Loading => centered(h_flex().gap_2().items_center().child(ui::spinner(cx.theme().primary)).child("Downloading the server copy..."), cx),
            DiffState::Failed(message) => centered(div().child(format!("Could not compare: {message}")), cx),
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

fn listen_for_strip_drag(view: Entity<DiffView>, window: &mut Window) {
    window.on_mouse_event({
        let view = view.clone();
        move |event: &MouseMoveEvent, phase, _, cx| {
            if phase.bubble() && event.dragging() {
                view.update(cx, |this, cx| {
                    if this.dragging_strip {
                        this.scroll_to_strip_y(event.position.y, cx);
                    }
                });
            }
        }
    });
    window.on_mouse_event(move |_: &MouseUpEvent, _, _, cx| {
        view.update(cx, |this, _| this.dragging_strip = false);
    });
}

fn centered(content: impl IntoElement, cx: &App) -> AnyElement {
    div().size_full().flex().items_center().justify_center().text_sm().text_color(cx.theme().muted_foreground).child(content).into_any_element()
}
