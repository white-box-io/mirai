//! The Todo page: issues and notes for one project, in a Linear-like layout.
//! This file holds the page state, the top bar and the keyboard. The list, detail panel and notes
//! live in `todo_list.rs`, `todo_detail.rs` and `notes_view.rs`. The data is `agent::todos`.

use std::collections::HashSet;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, SystemTime};

use agent::thread::ThreadState;
use agent::todos::{Filter, Priority, Status, Todo, TodoStore, file_stamp};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Icon, Selectable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use hub::{HubCall, HubHandle};
use ui::kit::tokens;

use crate::notes_view::NoteInputs;
use crate::todo_detail::DetailInputs;

const COMPACT_BELOW: f32 = 560.;
const NARROW_BELOW: f32 = 680.;
const DEFAULT_DETAIL_WIDTH: f32 = 420.;
const MIN_DETAIL_WIDTH: f32 = 320.;
const MAX_DETAIL_SHARE: f32 = 0.7;
const WATCH_EVERY: Duration = Duration::from_secs(2);

static ROOT_LEFT: AtomicU32 = AtomicU32::new(0);
static ROOT_WIDTH: AtomicU32 = AtomicU32::new(0);
static DETAIL_WIDTH: AtomicU32 = AtomicU32::new(0);

pub(crate) enum TodoEvent {
    OpenThread(String),
    /// Run this todo as a race on several agents.
    Race { folder: String, prompt: String, todo_id: u64 },
    /// Show the results of this todo's open race.
    OpenRace { todo_id: u64 },
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tab {
    Issues,
    Notes,
}

pub(crate) struct TodoView {
    pub(crate) hub: HubHandle,
    pub(crate) folder: String,
    picked_project: bool,
    pub(crate) store: TodoStore,
    stamp: Option<SystemTime>,
    pub(crate) tab: Tab,
    pub(crate) filter: Filter,
    pub(crate) search: Entity<InputState>,
    pub(crate) quick_add: Entity<InputState>,
    pub(crate) focus: FocusHandle,
    wants_focus: bool,
    /// The row the keyboard is on.
    pub(crate) cursor: Option<u64>,
    /// Rows ticked with X.
    pub(crate) selected: HashSet<u64>,
    pub(crate) detail: Option<DetailInputs>,
    pub(crate) collapsed: HashSet<Status>,
    pub(crate) note: Option<NoteInputs>,
    pub(crate) message: Option<String>,
    pub(crate) agent_choice: agent::store::TodoAgentChoice,
    /// Todos that have an open race.
    pub(crate) race_todo_ids: Vec<u64>,
    resizing: bool,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<TodoEvent> for TodoView {}

pub(crate) fn folder_name(folder: &str) -> String {
    let trimmed = folder.trim_end_matches(['/', '\\']);
    trimmed.rsplit(['/', '\\']).next().unwrap_or(trimmed).to_string()
}

pub(crate) fn status_icon_name(status: Status) -> &'static str {
    match status {
        Status::Backlog => "circle-dashed",
        Status::Todo => "circle",
        Status::InProgress => "circle-half",
        Status::Done => "check-circle",
        Status::Cancelled => "x-circle",
    }
}

pub(crate) fn priority_icon_name(priority: Priority) -> &'static str {
    match priority {
        Priority::None => "priority-none",
        Priority::Low => "priority-low",
        Priority::Medium => "priority-medium",
        Priority::High => "priority-high",
        Priority::Urgent => "priority-urgent",
    }
}

pub(crate) fn status_glyph(status: Status, cx: &App) -> Icon {
    let theme = cx.theme();
    let color = match status {
        Status::Backlog | Status::Done | Status::Cancelled => theme.muted_foreground,
        Status::Todo | Status::InProgress => theme.foreground,
    };
    ui::mirai_icon(status_icon_name(status)).size(tokens::ICON_16).text_color(color)
}

pub(crate) fn priority_glyph(priority: Priority, cx: &App) -> Icon {
    let theme = cx.theme();
    let color = match priority {
        Priority::Urgent => theme.danger,
        Priority::None => theme.muted_foreground.opacity(0.6),
        _ => theme.muted_foreground,
    };
    ui::mirai_icon(priority_icon_name(priority)).size(tokens::ICON_16).text_color(color)
}

pub(crate) fn status_items(menu: PopupMenu, view: &Entity<TodoView>, id: u64, current: Status) -> PopupMenu {
    Status::ALL.into_iter().fold(menu, |menu, status| {
        let view = view.clone();
        menu.item(PopupMenuItem::new(status.label()).checked(status == current).on_click(move |_, _, cx| view.update(cx, |this, cx| this.set_status(id, status, cx))))
    })
}

pub(crate) fn priority_items(menu: PopupMenu, view: &Entity<TodoView>, id: u64, current: Priority) -> PopupMenu {
    Priority::ALL.into_iter().fold(menu, |menu, priority| {
        let view = view.clone();
        menu.item(PopupMenuItem::new(priority.label()).checked(priority == current).on_click(move |_, _, cx| view.update(cx, |this, cx| this.set_priority(id, priority, cx))))
    })
}

/// "Dec 3" for a `YYYY-MM-DD` date.
pub(crate) fn due_label(due: &str) -> String {
    chrono::NaiveDate::parse_from_str(due.trim(), "%Y-%m-%d").map(|date| date.format("%b %-d").to_string()).unwrap_or_else(|_| due.to_string())
}

pub(crate) fn due_color(due: &str, cx: &App) -> Hsla {
    let theme = cx.theme();
    match agent::todos::days_until(due) {
        Some(days) if days < 0 => theme.danger,
        Some(days) if days <= 1 => theme.warning,
        _ => theme.muted_foreground,
    }
}

pub(crate) fn label_chip(label: &str, cx: &App) -> Div {
    let theme = cx.theme();
    div().flex_none().px_1p5().h(px(18.)).flex().items_center().text_size(tokens::text_ui_2xs(cx)).rounded(tokens::radius_sm()).border_1().border_color(tokens::border(cx)).text_color(theme.muted_foreground).child(label.to_string())
}

pub(crate) fn detail_width() -> f32 {
    let saved = f32::from_bits(DETAIL_WIDTH.load(Ordering::Relaxed));
    if saved > 0. { saved } else { DEFAULT_DETAIL_WIDTH }
}

fn restore_detail_width() {
    let saved = agent::store::load_preferences().todo_detail_width;
    if saved >= MIN_DETAIL_WIDTH {
        DETAIL_WIDTH.store(saved.to_bits(), Ordering::Relaxed);
    }
}

fn save_detail_width() {
    let mut preferences = agent::store::load_preferences();
    preferences.todo_detail_width = detail_width();
    agent::store::save_preferences(&preferences);
}

pub(crate) fn root_width() -> f32 {
    f32::from_bits(ROOT_WIDTH.load(Ordering::Relaxed))
}

/// Measures the page so the layout can react to a narrow pane and a drag can turn the mouse x into a width.
fn width_probe() -> impl IntoElement {
    canvas(
        |bounds, window, _| {
            let width = f32::from(bounds.size.width);
            ROOT_LEFT.store(f32::from(bounds.origin.x).to_bits(), Ordering::Relaxed);
            let old = f32::from_bits(ROOT_WIDTH.swap(width.to_bits(), Ordering::Relaxed));
            let crossed = (old < COMPACT_BELOW) != (width < COMPACT_BELOW) || (old < NARROW_BELOW) != (width < NARROW_BELOW);
            if crossed || old == 0. {
                window.refresh();
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size_full()
}

impl TodoView {
    pub(crate) fn new(hub: HubHandle, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let folder = hub.read().working_folder.clone();
        let store = TodoStore::load(&folder);
        let stamp = file_stamp(&folder);
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search"));
        let quick_add = cx.new(|cx| InputState::new(window, cx).placeholder("Add an issue: type a title, press Enter"));
        let subscriptions = vec![
            cx.subscribe_in(&search, window, |this, search, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) {
                    this.filter.query = search.read(cx).value().to_string();
                    cx.notify();
                }
            }),
            cx.subscribe_in(&quick_add, window, |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.add_from_quick_row(window, cx);
                }
            }),
        ];
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(WATCH_EVERY).await;
                if this.update(cx, |this, cx| this.reload_if_changed(cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        restore_detail_width();
        let agent_choice = crate::todo_agent::saved_choice(&folder);
        Self {
            hub,
            folder,
            picked_project: false,
            store,
            stamp,
            tab: Tab::Issues,
            filter: Filter::default(),
            search,
            quick_add,
            focus: cx.focus_handle(),
            wants_focus: true,
            cursor: None,
            selected: HashSet::new(),
            detail: None,
            collapsed: HashSet::new(),
            note: None,
            message: None,
            agent_choice,
            race_todo_ids: Vec::new(),
            resizing: false,
            _subscriptions: subscriptions,
        }
    }

}

mod data;
mod threads;
mod keys;
mod render_parts;
mod render_root;