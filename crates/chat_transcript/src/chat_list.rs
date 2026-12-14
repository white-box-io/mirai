//! The conversation of a thread or leader chat as a virtual list: only rows on screen are built and laid
//! out, only the last reply is regrouped when the chat grows, and older blocks wait behind "Show earlier".
//! Cost per frame stays the same for a chat of ten messages or of 100,000.

use std::cell::RefCell;
use std::collections::HashSet;

use agent::thread::{ChatItem, ThreadState};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit::*;
use hub::{HubCall, HubHandle};

#[path = "compacted_item.rs"]
mod compacted_item;
#[path = "tool_details_view.rs"]
mod tool_details_view;

use crate::chat_rows::{ChatRows, RowsChange};
use crate::step_groups::{self, Block};

/// Notes in a row as one quiet wrapped line, each text once: "moved to OpenCode 09 · model → glm-4.7".
fn notes_line(items: &[ChatItem], notes: &[usize], cx: &App) -> impl IntoElement {
    let mut texts: Vec<&str> = Vec::new();
    for text in notes.iter().filter_map(|&index| match items.get(index) {
        Some(ChatItem::Note(text)) => Some(text.as_str()),
        _ => None,
    }) {
        texts.push(text);
    }
    let counted = count_duplicates(&texts);
    v_flex().w_full().children(counted.into_iter().map(|(text, count)| ui::notice_line(text, count, cx)))
}

/// Collapses consecutive equal notices into (text, times).
fn count_duplicates<'a>(texts: &[&'a str]) -> Vec<(&'a str, usize)> {
    let mut counted: Vec<(&str, usize)> = Vec::new();
    for &text in texts {
        match counted.last_mut() {
            Some((last, count)) if *last == text => *count += 1,
            _ => counted.push((text, 1)),
        }
    }
    counted
}

/// Blocks the list holds at first; "Show earlier" adds this many more.
const BLOCKS_PER_PAGE: usize = 200;

/// What the hover buttons on a message do; the owning view implements them (see `chat_branch.rs`).
pub trait ChatActions: Sized {
    fn branch_from(&mut self, thread_id: String, item_index: usize, window: &mut Window, cx: &mut Context<Self>);
    fn restore_to(&mut self, thread_id: String, item_index: usize, window: &mut Window, cx: &mut Context<Self>);
}

fn action_button<V: ChatActions + 'static>(id: String, icon: &'static str, tooltip: &'static str, on_click: impl Fn(&mut V, &mut Window, &mut Context<V>) + 'static, cx: &mut Context<V>) -> AnyElement {
    Button::new(SharedString::from(id)).ghost().with_size(ui::ICON_BUTTON).icon(ui::mirai_icon(icon)).tooltip(tooltip).on_click(cx.listener(move |view, _, window, cx| on_click(view, window, cx))).into_any_element()
}

/// Puts your message back into the message box; sending it again is your choice.
fn edit_button<V: ChatActions + 'static>(id: String, text: String, cx: &mut Context<V>) -> AnyElement {
    Button::new(SharedString::from(id))
        .ghost()
        .with_size(ui::ICON_BUTTON)
        .icon(ui::mirai_icon("pencil"))
        .tooltip("Edit message")
        .on_click(cx.listener(move |_, _, _, cx| {
            crate::composer_handoff::request_edit(&text);
            cx.notify();
        }))
        .into_any_element()
}

/// Under a cached answer: sends the question to the agent again.
fn run_again_button(index: usize, thread_id: &str, hub: &HubHandle) -> AnyElement {
    let hub = hub.clone();
    let thread_id = thread_id.to_string();
    Button::new(SharedString::from(format!("{thread_id}-run-again-{index}")))
        .ghost()
        .xsmall()
        .icon(ui::mirai_icon("refresh"))
        .label("Run again")
        .on_click(move |_, _, _| hub.send(HubCall::RunAgain { thread_id: thread_id.clone() }))
        .into_any_element()
}

/// Branch on every message; "Restore to here" on your messages that have a restore point.
fn message_actions<V: ChatActions + 'static>(index: usize, item: &ChatItem, thread_id: &str, hub: &HubHandle, editable: bool, cx: &mut Context<V>) -> Vec<AnyElement> {
    let mut actions = Vec::new();
    if let (true, ChatItem::User(text)) = (editable, item) {
        actions.push(edit_button(format!("{thread_id}-edit-{index}"), text.clone(), cx));
    }
    if matches!(item, ChatItem::Cached { .. }) {
        actions.push(run_again_button(index, thread_id, hub));
        return actions;
    }
    if !matches!(item, ChatItem::User(_) | ChatItem::Agent(_)) {
        return actions;
    }
    if matches!(item, ChatItem::User(_)) && agent::checkpoints::has(thread_id, index) {
        let thread_id = thread_id.to_string();
        actions.push(action_button(format!("{thread_id}-restore-{index}"), "undo", "Restore files to here", move |view: &mut V, window, cx| view.restore_to(thread_id.clone(), index, window, cx), cx));
    }
    if let ChatItem::Agent(reply) = item {
        actions.extend(crate::voice_speaker::speak_button(thread_id, index, reply));
    }
    let thread_id = thread_id.to_string();
    actions.push(action_button(format!("{thread_id}-branch-{index}"), "branch", "Branch from here", move |view: &mut V, window, cx| view.branch_from(thread_id.clone(), index, window, cx), cx));
    actions
}

/// How the owning view reaches its `ChatList` from list callbacks.
pub type ChatListOf<V> = fn(&mut V) -> &mut ChatList;

pub struct ChatList {
    hub: HubHandle,
    open_path: ui::OpenPath,
    /// Element ids start with this, so two lists in one window never share ids.
    id_prefix: &'static str,
    /// Rows centred at reading width (worker threads) instead of full width (leader panel).
    reading_width: bool,
    thread_id: Option<String>,
    rows: ChatRows,
    state: ListState,
    /// First block in the list; older ones wait behind "Show earlier".
    shown_from: usize,
    /// Open step groups: (thread, reply key).
    open_groups: HashSet<(String, usize)>,
    /// Groups that were just opened this frame (for animation). Using RefCell for interior mutability.
    just_opened: RefCell<HashSet<(String, usize)>>,
}

impl ChatList {
    pub fn new<V: 'static>(hub: HubHandle, open_path: ui::OpenPath, id_prefix: &'static str, reading_width: bool, cx: &mut Context<V>) -> Self {
        let state = ListState::new(0, ListAlignment::Top, px(800.));
        state.set_follow_mode(FollowMode::Tail);
        let view = cx.entity().downgrade();
        let was_following = std::cell::Cell::new(true);
        // Redraw only when following starts or stops (the "Latest" button), not on every scroll step.
        state.set_scroll_handler(move |event, _, cx| {
            if was_following.replace(event.is_following_tail) != event.is_following_tail {
                let _ = view.update(cx, |_, cx| cx.notify());
            }
        });
        Self { hub, open_path, id_prefix, reading_width, thread_id: None, rows: ChatRows::default(), state, shown_from: 0, open_groups: HashSet::new(), just_opened: RefCell::new(HashSet::new()) }
    }

    /// Shows another thread (or none). The same thread again keeps its scroll place.
    pub fn show(&mut self, thread_id: Option<&str>) {
        if self.thread_id.as_deref() != thread_id {
            self.thread_id = thread_id.map(String::from);
            self.rows = ChatRows::default();
        }
    }

    pub fn is_following(&self) -> bool {
        self.state.is_following_tail()
    }

    /// Brings the list in line with the hub. Call once per render, before drawing.
    pub fn sync(&mut self) {
        let Some(thread_id) = self.thread_id.clone() else { return };
        let hub = self.hub.read();
        let Some(thread) = hub.thread(&thread_id) else { return };
        let running = thread.state == ThreadState::Running || thread.queued_prompt.is_some();
        let change = self.rows.update(&thread_id, &thread.items, running);
        crate::voice_speaker::auto_read(&thread_id, &thread.items, running);
        drop(hub);
        self.apply_change(change);
    }

    fn apply_change(&mut self, change: RowsChange) {
        match change {
            RowsChange::None => {}
            RowsChange::Reset => {
                self.shown_from = self.rows.blocks().len().saturating_sub(BLOCKS_PER_PAGE);
                self.state.reset(self.row_count());
                self.state.set_follow_mode(FollowMode::Tail);
            }
            RowsChange::Splice { old_range, new_count } => {
                let start = old_range.start.max(self.shown_from);
                let old_end = old_range.end.max(self.shown_from);
                let new_end = (old_range.start + new_count).max(self.shown_from);
                self.state.splice(self.row_of(start)..self.row_of(old_end), new_end.saturating_sub(start));
            }
            RowsChange::LastGrew => {
                let count = self.state.item_count();
                if count > 0 {
                    self.state.remeasure_items(count - 1..count);
                }
            }
        }
    }

    fn earlier_rows(&self) -> usize {
        usize::from(self.shown_from > 0)
    }

    fn row_count(&self) -> usize {
        self.rows.blocks().len().saturating_sub(self.shown_from) + self.earlier_rows()
    }

    fn row_of(&self, block: usize) -> usize {
        block.saturating_sub(self.shown_from) + self.earlier_rows()
    }

    /// Adds the page of blocks before the first shown one; the message you were reading stays in place.
    fn show_earlier(&mut self) {
        let old_earlier_rows = self.earlier_rows();
        let first = self.shown_from.saturating_sub(BLOCKS_PER_PAGE);
        let added = self.shown_from.saturating_sub(first);
        self.shown_from = first;
        let new_earlier_rows = self.earlier_rows();
        self.state.splice(0..old_earlier_rows, added + new_earlier_rows);
        self.state.scroll_to(ListOffset { item_ix: added + new_earlier_rows, offset_in_item: px(0.) });
    }

    fn toggle_group(&mut self, key: usize, row: usize) {
        let Some(thread_id) = self.thread_id.clone() else { return };
        let entry = (thread_id, key);
        if !self.open_groups.remove(&entry) {
            // Opening the group - mark it as just opened for animation
            self.open_groups.insert(entry.clone());
            self.just_opened.borrow_mut().insert(entry);
        }
        self.state.remeasure_items(row..row + 1);
    }

    /// The list with its scrollbar and the "Latest" button.
    pub fn element<V: ChatActions + 'static>(&self, of: ChatListOf<V>, cx: &mut Context<V>) -> Div {
        let rows = list(self.state.clone(), cx.processor(move |view: &mut V, row, _, cx| of(view).render_row(row, of, cx))).size_full();
        // Like Zed's agent panel: reading older messages is never interrupted; "Latest" jumps to the end.
        let jump_to_latest = (!self.is_following()).then(|| {
            div().absolute().bottom_2().right_4().child(
                Button::new(SharedString::from(format!("{}-jump-to-latest", self.id_prefix))).icon(ui::mirai_icon("arrow-down")).label("Latest").on_click(cx.listener(move |view, _, _, cx| {
                    of(view).state.set_follow_mode(FollowMode::Tail);
                    cx.notify();
                })),
            )
        });
        
        // Clear just_opened after rendering to avoid re-animating
        self.just_opened.borrow_mut().clear();
        
        div().relative().flex_1().min_h_0().child(rows).vertical_scrollbar(&self.state).children(jump_to_latest)
    }

    fn render_row<V: ChatActions + 'static>(&self, row: usize, of: ChatListOf<V>, cx: &mut Context<V>) -> AnyElement {
        let element = self.row_content(row, of, cx);
        if !self.reading_width {
            return div().w_full().px_3().py_1().child(element).into_any_element();
        }
        // A list row takes the list's width, so the reading column is centred inside a full-width row.
        h_flex().w_full().justify_center().child(div().w_full().max_w(ui::synara::CHAT_MAX_WIDTH).px_4().py_2().child(element)).into_any_element()
    }

    /// A plain message copied out of the hub, so the (slow) drawing of it runs without the hub lock.
    fn plain_item_of_row(&self, row: usize) -> Option<(usize, ChatItem, Option<String>, String)> {
        let hub = self.hub.read();
        let thread = self.thread_id.as_deref().and_then(|thread_id| hub.thread(thread_id))?;
        let block_index = (self.shown_from + row).checked_sub(self.earlier_rows())?;
        let Some(Block::Item(index)) = self.rows.blocks().get(block_index) else { return None };
        match thread.items.get(*index)? {
            ChatItem::Compacted(_) | ChatItem::Plan(_) => None,
            item => Some((*index, item.clone(), thread.sent_label(*index), thread.id.clone())),
        }
    }

    fn row_content<V: ChatActions + 'static>(&self, row: usize, of: ChatListOf<V>, cx: &mut Context<V>) -> AnyElement {
        if let Some((index, item, sent_label, thread_id)) = self.plain_item_of_row(row) {
            if matches!(item, ChatItem::Tool { .. }) {
                return self.tool_item(index, &item, &thread_id, row, of, cx);
            }
            let actions = message_actions(index, &item, &thread_id, &self.hub, self.reading_width, cx);
            return ui::chat_item(index, &item, sent_label, &thread_id, &self.open_path, actions, cx);
        }
        let hub = self.hub.read();
        let Some(thread) = self.thread_id.as_deref().and_then(|thread_id| hub.thread(thread_id)) else { return div().into_any_element() };
        let earlier_rows = self.earlier_rows();
        if row < earlier_rows {
            return self.render_show_earlier(of, cx).into_any_element();
        }
        let block_index = (self.shown_from + row).saturating_sub(earlier_rows);
        match self.rows.blocks().get(block_index) {
            Some(Block::Item(index)) => match thread.items.get(*index) {
                Some(ChatItem::Compacted(summary)) => self.render_folded(ui::COMPACTED_TITLE, summary, *index, row, &thread.id, of, cx),
                Some(ChatItem::Plan(plan)) => self.render_folded(ui::PLAN_TITLE, plan, *index, row, &thread.id, of, cx),
                _ => div().into_any_element(),
            },
            Some(Block::Steps { key, items: steps, tool_count }) => {
                let running = (thread.state == ThreadState::Running || thread.queued_prompt.is_some()) && self.rows.is_in_last_reply(block_index);
                self.render_step_group(&thread.items, &thread.id, *key, steps, *tool_count, running, row, of, cx).into_any_element()
            }
            Some(Block::Notes(notes)) => notes_line(&thread.items, notes, cx).into_any_element(),
            None => div().into_any_element(),
        }
    }

    fn render_show_earlier<V: 'static>(&self, of: ChatListOf<V>, cx: &mut Context<V>) -> impl IntoElement + use<V> {
        h_flex().w_full().py_1().justify_center().child(
            Button::new(SharedString::from(format!("{}-show-earlier", self.id_prefix)))
                .ghost()
                .xsmall()
                .icon(ui::mirai_icon("arrow-up"))
                .label(format!("Show earlier ({} more)", self.shown_from))
                .on_click(cx.listener(move |view, _, _, cx| {
                    of(view).show_earlier();
                    cx.notify();
                })),
        )
    }

    /// A folded reply: one clickable line; open, it lists the steps indented under it.
    #[allow(clippy::too_many_arguments)]
    fn render_step_group<V: 'static>(&self, items: &[ChatItem], thread_id: &str, key: usize, steps: &[usize], tool_count: usize, running: bool, row: usize, of: ChatListOf<V>, cx: &mut Context<V>) -> impl IntoElement + use<V> {
        let theme = cx.theme().clone();
        let open = self.open_groups.contains(&(thread_id.to_string(), key));
        let animate = self.just_opened.borrow().contains(&(thread_id.to_string(), key));
        
        let header = h_flex()
            .id(SharedString::from(format!("{}-steps-{thread_id}-{key}", self.id_prefix)))
            .gap_1p5()
            .items_center()
            .cursor_pointer()
            .text_size(px(13.))
            .text_color(theme.muted_foreground)
            .hover(|style| style.text_color(theme.foreground))
            .child(ui::mirai_icon(if open { "chevron-down" } else { "chevron-right" }))
            .child({
                // Summary text with shimmer animation while running
                let summary_text = step_groups::summary(items, steps, tool_count, running);
                if running {
                    // Animated version
                    let shimmer_id = SharedString::from(format!("{}-shimmer-{}-{}", self.id_prefix, thread_id, key));
                    ui::animation_gate::animate_in_own_view(cx, shimmer_id.clone(), move || {
                        ui::animation_gate::animate_while_active(
                            div().min_w_0().truncate().child(summary_text.clone()),
                            shimmer_id.clone(),
                            1700,
                            |div, delta| div.opacity(0.5 + 0.5 * (1.0 - (delta * std::f32::consts::TAU).cos()) / 2.0),
                        )
                    })
                } else {
                    // Non-animated version
                    div().min_w_0().truncate().child(summary_text).into_any_element()
                }
            })
            .on_click(cx.listener(move |view, _, _, cx| {
                of(view).toggle_group(key, row);
                cx.notify();
            }));
        let mut group = v_flex().w_full().gap_1().child(header);
        if open {
            let mut body = v_flex().w_full().min_w_0().gap(px(4.)).py_1();
            let notices: Vec<&str> = steps
                .iter()
                .filter_map(|&index| match items.get(index) {
                    Some(ChatItem::Note(text)) => Some(text.as_str()),
                    _ => None,
                })
                .collect();
            for (row_idx, &index) in steps.iter().enumerate() {
                if let Some(item) = items.get(index).filter(|item| !matches!(item, ChatItem::Note(_))) {
                    let chat_row = if matches!(item, ChatItem::Tool { .. }) {
                        self.tool_item(index, item, thread_id, row, of, cx)
                    } else {
                        ui::chat_item(index, item, None, thread_id, &self.open_path, Vec::new(), cx)
                    };
                    let chat_row = div().w_full().min_w_0().child(chat_row);

                    // Wrap in animated container if this group was just opened
                    if animate {
                        let delay_ms = 90.0 + (row_idx as f32 * 90.0);
                        let total_ms = delay_ms + 360.0;
                        let animated_row = div()
                            .w_full()
                            .min_w_0()
                            .with_animation(
                                format!("{}-row-{}-{}-{}", self.id_prefix, thread_id, key, row_idx),
                                gpui::Animation::new(std::time::Duration::from_millis(total_ms as u64)),
                                move |div, delta| {
                                    // Calculate progress considering delay
                                    let time_ms = delta * total_ms;
                                    if time_ms < delay_ms {
                                        // Still in delay period - invisible
                                        div.opacity(0.0)
                                    } else {
                                        // Animation period (360ms)
                                        let anim_progress = ((time_ms - delay_ms) / 360.0).min(1.0);
                                        // Ease out: starts fast, ends slow
                                        let eased = 1.0 - (1.0 - anim_progress).powi(3);
                                        div.opacity(eased as f32)
                                    }
                                }
                            )
                            .child(chat_row);
                        body = body.child(animated_row);
                    } else {
                        // No animation for already-open groups
                        body = body.child(chat_row);
                    }
                }
            }
            for (text, count) in count_duplicates(&notices) {
                body = body.child(ui::notice_line(text, count, cx));
            }
            group = group.child(body);
        }
        group
    }
}
