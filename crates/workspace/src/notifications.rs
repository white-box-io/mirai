//! Notification center, like VS Code's: every notice is kept in a list behind a bell in the top bar.
//! The toasts stay; this is where an old one can be read again.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use ui::kit::shell::icon_button::small_icon_button;
use ui_probe::ProbeExt as _;

use crate::sidebar::relative_time;
use crate::{MiraiWindow, NoticeKind, notice_kind};

const HISTORY_LIMIT: usize = 200;
const PANEL_WIDTH: Pixels = px(380.);
const PANEL_MAX_HEIGHT: Pixels = px(420.);
/// Puts the panel under the bell at the right of the top bar.
const PANEL_RIGHT: Pixels = px(150.);
const OUTSIDE_CLICK_GUARD: Duration = Duration::from_millis(400);

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum NoticeTopic {
    ReplyDone,
    ApprovalNeeded,
    Error,
    Upload,
    Download,
    Info,
}

#[derive(Clone)]
pub(crate) enum NoticeTarget {
    Thread(String),
    File(PathBuf),
}

struct NoticeEntry {
    message: String,
    topic: NoticeTopic,
    target: Option<NoticeTarget>,
    at: Instant,
}

type NoticeMeta = (NoticeTopic, Option<NoticeTarget>);

pub(crate) struct NoticeCenter {
    /// Newest first.
    entries: Vec<NoticeEntry>,
    unread: usize,
    open: bool,
    focus: FocusHandle,
    /// What had focus before the panel opened; it gets focus back on close.
    previous_focus: Option<FocusHandle>,
    /// When the panel last closed: a click on the bell that closes it by clicking outside must not reopen it.
    closed_at: Option<Instant>,
    scroll: ScrollHandle,
    /// Topic and target for the next status-bar notice that arrives through `record`.
    next_meta: Option<NoticeMeta>,
}

impl NoticeCenter {
    pub(crate) fn new(cx: &mut Context<MiraiWindow>) -> Self {
        Self { entries: Vec::new(), unread: 0, open: false, focus: cx.focus_handle(), previous_focus: None, closed_at: None, scroll: ScrollHandle::new(), next_meta: None }
    }

    pub(crate) fn tag_next(&mut self, topic: NoticeTopic, target: Option<NoticeTarget>) {
        self.next_meta = Some((topic, target));
    }

    pub(crate) fn record(&mut self, message: String) {
        let (topic, target) = self.next_meta.take().unwrap_or_else(|| (topic_from_kind(&notice_kind(&message)), None));
        self.record_notice(topic, message, target);
    }

    pub(crate) fn record_notice(&mut self, topic: NoticeTopic, message: String, target: Option<NoticeTarget>) {
        self.entries.insert(0, NoticeEntry { message, topic, target, at: Instant::now() });
        self.entries.truncate(HISTORY_LIMIT);
        self.unread = (self.unread + 1).min(self.entries.len());
    }

    pub(crate) fn unread(&self) -> usize {
        self.unread
    }

    pub(crate) fn latest_messages(&self, count: usize) -> Vec<String> {
        self.entries.iter().take(count).map(|entry| entry.message.clone()).collect()
    }

    pub(crate) fn is_open(&self) -> bool {
        self.open
    }
}

fn topic_from_kind(kind: &NoticeKind) -> NoticeTopic {
    match kind {
        NoticeKind::Error => NoticeTopic::Error,
        _ => NoticeTopic::Info,
    }
}

impl MiraiWindow {
    pub(crate) fn toggle_notifications(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.notice_center.open {
            self.close_notifications(window, cx);
            return;
        }
        let just_closed = self.notice_center.closed_at.is_some_and(|closed_at| closed_at.elapsed() < OUTSIDE_CLICK_GUARD);
        if just_closed {
            return;
        }
        let previous_focus = window.focused(cx).filter(|focused| *focused != self.notice_center.focus);
        let center = &mut self.notice_center;
        center.previous_focus = previous_focus;
        center.open = true;
        // Seeing the list counts as reading it, so the bell's count clears on open.
        center.unread = 0;
        window.focus(&center.focus, cx);
        cx.notify();
    }

    fn close_notifications(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let center = &mut self.notice_center;
        center.open = false;
        center.closed_at = Some(Instant::now());
        if let Some(previous_focus) = center.previous_focus.take() {
            window.focus(&previous_focus, cx);
        }
        cx.notify();
    }

    pub(crate) fn record_notice(&mut self, topic: NoticeTopic, message: String, target: Option<NoticeTarget>, cx: &mut Context<Self>) {
        self.notice_center.record_notice(topic, message, target);
        cx.notify();
    }

    /// Learns from the hub which threads just finished, failed or started waiting for approval.
    pub(crate) fn note_thread_changes(&mut self, cx: &mut Context<Self>) {
        let mut notices: Vec<(NoticeTopic, String, Option<NoticeTarget>)> = Vec::new();
        {
            let hub = self.hub.read();
            for thread in &hub.threads {
                let state = thread.state;
                let waiting = thread.pending_permission.is_some();
                let Some(seen) = self.seen_thread_states.get_mut(&thread.id) else {
                    self.seen_thread_states.insert(thread.id.clone(), (state, waiting));
                    continue;
                };
                let (was_state, was_waiting) = *seen;
                let title = &thread.title;
                if waiting && !was_waiting {
                    notices.push((NoticeTopic::ApprovalNeeded, format!("{title}: needs approval"), Some(NoticeTarget::Thread(thread.id.clone()))));
                } else if was_state == agent::thread::ThreadState::Running && state == agent::thread::ThreadState::Failed {
                    notices.push((NoticeTopic::Error, format!("{title}: worker error"), Some(NoticeTarget::Thread(thread.id.clone()))));
                } else if was_state == agent::thread::ThreadState::Running && state == agent::thread::ThreadState::Idle {
                    notices.push((NoticeTopic::ReplyDone, format!("{title}: reply done"), Some(NoticeTarget::Thread(thread.id.clone()))));
                }
                *seen = (state, waiting);
            }
            if self.seen_thread_states.len() != hub.threads.len() {
                let live: std::collections::HashSet<&str> = hub.threads.iter().map(|thread| thread.id.as_str()).collect();
                self.seen_thread_states.retain(|id, _| live.contains(id.as_str()));
            }
        }
        for (topic, message, target) in notices {
            self.record_notice(topic, message, target, cx);
        }
        self.mark_open_thread_seen();
    }

    fn clear_notifications(&mut self, cx: &mut Context<Self>) {
        self.notice_center.entries.clear();
        self.notice_center.unread = 0;
        cx.notify();
    }

    fn mark_notifications_read(&mut self, cx: &mut Context<Self>) {
        self.notice_center.unread = 0;
        cx.notify();
    }

    pub(crate) fn render_notification_panel(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let center = &self.notice_center;
        let rows: Vec<_> = center.entries.iter().enumerate().map(|(index, entry)| self.render_notification_row(index, entry, cx)).collect();
        let list = if rows.is_empty() {
            div().px_3().py_4().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.muted_foreground).child("No notifications").into_any_element()
        } else {
            div()
                .relative()
                .min_h_0()
                .child(div().id("notification-rows").max_h(PANEL_MAX_HEIGHT).overflow_y_scroll().track_scroll(&center.scroll).child(v_flex().children(rows)))
                .vertical_scrollbar(&center.scroll)
                .into_any_element()
        };
        ui::kit::menu::popover_surface(cx)
            .id("notification-panel")
            .probe("notification-panel", "panel", "Notifications")
            .track_focus(&center.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    this.close_notifications(window, cx);
                }
            }))
            .on_mouse_down_out(cx.listener(|this, _, window, cx| this.close_notifications(window, cx)))
            .absolute()
            .top(theme::sizes::TITLE_BAR_HEIGHT + px(6.))
            .right(PANEL_RIGHT)
            .w(PANEL_WIDTH)
            .max_h(PANEL_MAX_HEIGHT + px(40.))
            .occlude()
            .child(
                h_flex()
                    .h(px(32.))
                    .flex_none()
                    .px_3()
                    .gap_1()
                    .items_center()
                    .border_b_1()
                    .border_color(theme::palette(cx).line)
                    .child(div().flex_1().text_size(ui::kit::tokens::text_ui(cx)).font_weight(FontWeight::MEDIUM).child("Notifications"))
                    .when(center.unread() > 0, |header| {
                        header.child(Button::new("notifications-read").ghost().h(px(26.)).label("Mark all read").on_click(cx.listener(|this, _, _, cx| this.mark_notifications_read(cx))))
                    })
                    .when(!center.entries.is_empty(), |header| {
                        header.child(Button::new("notifications-clear").ghost().h(px(26.)).label("Clear").on_click(cx.listener(|this, _, _, cx| this.clear_notifications(cx))))
                    })
                    .child(
                        small_icon_button("notifications-close", "close", cx)
                            .tooltip("Close")
                            .on_click(cx.listener(|this, _, window, cx| this.close_notifications(window, cx))),
                    ),
            )
            .child(list)
            // The browser page and extension webviews step aside so the panel shows above them.
            .child(crate::browser_overlay::overlay_probe())
    }

    fn render_notification_row(&self, index: usize, entry: &NoticeEntry, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let dot_color = match entry.topic {
            NoticeTopic::ReplyDone => theme.success,
            NoticeTopic::ApprovalNeeded => theme.warning,
            NoticeTopic::Error => theme.danger,
            NoticeTopic::Upload | NoticeTopic::Download => theme.ring,
            NoticeTopic::Info => theme.muted_foreground,
        };
        let message = entry.message.clone();
        let target = entry.target.clone();
        h_flex()
            .id(SharedString::from(format!("notification-{index}")))
            .items_start()
            .gap_2()
            .px_3()
            .py_2()
            .border_b_1()
            .border_color(theme::palette(cx).line)
            .cursor_pointer()
            .hover(|row| row.bg(theme::palette(cx).hover))
            .on_click(cx.listener(move |this, _, window, cx| match target.clone() {
                Some(NoticeTarget::Thread(thread_id)) => {
                    this.close_notifications(window, cx);
                    this.open_thread(thread_id, cx);
                }
                Some(NoticeTarget::File(path)) => {
                    this.close_notifications(window, cx);
                    this.open_file(path, window, cx);
                }
                None => cx.write_to_clipboard(ClipboardItem::new_string(message.clone())),
            }))
            .child(div().mt(px(5.)).flex_none().size(px(8.)).rounded_full().bg(dot_color))
            .child(div().flex_1().min_w_0().text_size(ui::kit::tokens::text_ui(cx)).child(entry.message.clone()))
            .child(div().flex_none().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.muted_foreground).child(relative_time(entry.at.elapsed().as_secs())))
    }
}
