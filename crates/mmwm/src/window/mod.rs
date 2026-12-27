//! The mmwm window: its state and how it starts. Going between pages is in `pages.rs`, following the hub in
//! `hub_watch.rs`, drawing in `render.rs`.

pub mod actions;
mod hub_watch;
pub mod nav;
mod pages;
mod pulse;
pub mod regions;
mod render;
pub mod saved_layout;
mod tabs;
mod title_bar;

use std::collections::{HashMap, HashSet};

use gpui_kit::component::input::{InputEvent, TextareaState};
use gpui_kit::*;
use hub::{HubCall, HubHandle};
use ui::animation_gate;

use crate::composer::{AccessMenu, Draft, Suggest};
use crate::data::branches::Branches;
use crate::data::shown::Shown;
use crate::data::snapshot::Snapshot;
use crate::history::HistoryState;
use crate::home::ascii_mark::AsciiMark;
use crate::inbox::InboxState;
use crate::pull_request::PullRequestState;
use crate::quick_switch::QuickSwitch;
use crate::review::ReviewState;
use crate::sidebar::SidebarState;
use crate::thread::restore::{RestoreDialog, WentBack};
use crate::thread::timeline::Timeline;
use nav::{NavHistory, Page};
use regions::{Region, Regions};
use saved_layout::SavedLayout;

pub struct MmwmWindow {
    pub(crate) hub: HubHandle,
    pub(crate) snapshot: Snapshot,
    pub(crate) shown: Shown,
    hub_read: hub_watch::HubRead,
    pub(crate) nav: NavHistory,
    /// Open threads, in tab order.
    pub(crate) tabs: Vec<String>,
    pub(crate) show_sidebar: bool,
    pub(crate) show_right_panel: bool,
    pub(crate) sidebar: SidebarState,
    /// Older threads opened again from Projects: they show in Running.
    pub(crate) brought_back: HashSet<String>,
    /// Needs you items put off: (item key, unix time it comes back).
    pub(crate) snoozed: HashMap<String, u64>,

    /// Home: the folder the next thread starts in (None = the hub's working folder), and its account, model and
    /// thinking level, picked in the shared model picker.
    pub(crate) home_project: Option<String>,
    pub(crate) home_draft: crate::data::draft_choice::DraftChoice,
    /// Home: the next thread gets a worktree of its own. Picked each time, off by default.
    pub(crate) home_worktree: bool,

    pub(crate) composer: Entity<TextareaState>,
    /// Pictures and files that go with the next message.
    pub(crate) attached: Vec<std::path::PathBuf>,
    pub(crate) suggest: Suggest,
    pub(crate) access_menu: AccessMenu,
    pub(crate) composer_row_width: ui::kit::composer::ControlRowWidth,
    /// Unsent messages by page (thread id, or "" for Home), so a draft stays with its thread.
    drafts: HashMap<String, Draft>,

    pub(crate) timeline: Timeline,
    /// Step groups you opened or closed ("thread:key"); the rest are open while they run.
    pub(crate) open_groups: HashMap<String, bool>,
    /// Steps opened to show their input and output, or their diff.
    pub(crate) open_steps: HashSet<String>,
    pub(crate) restore: Option<RestoreDialog>,
    /// The last "Go back", so the chat can offer to undo it.
    pub(crate) went_back: Option<WentBack>,

    pub(crate) review: ReviewState,
    pub(crate) pull_request: PullRequestState,
    pub(crate) inbox: InboxState,
    pub(crate) history: HistoryState,
    pub(crate) quick_switch: Option<QuickSwitch>,

    pub(crate) mark: AsciiMark,
    pub(crate) branches: Branches,
    regions: Regions,
    /// The pulse frame every working mark is drawn from.
    pub(crate) frame: u32,
    pub(crate) window_active: bool,
    pub(crate) focus_handle: FocusHandle,
    saved_layout: SavedLayout,
    _subscriptions: Vec<Subscription>,
    _tasks: Vec<Task<()>>,
}

impl MmwmWindow {
    pub fn new(hub: HubHandle, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let composer = cx.new(|cx| TextareaState::new(window, cx).auto_grow(1, 10).submit_on_enter(true).placeholder("Ask anything, @ to mention, / for actions"));
        let window_id = window.window_handle().window_id();
        let subscriptions = vec![
            cx.observe_self(|this, cx| this.redraw_everything(cx)),
            cx.subscribe_in(&composer, window, Self::on_composer_event),
            cx.observe_window_activation(window, |this, window, cx| this.on_activation(window.is_window_active(), window.window_handle().window_id(), cx)),
            cx.on_release(move |_, _| animation_gate::forget_window(window_id)),
        ];
        let tasks = vec![hub_watch::watch_hub(hub.clone(), cx), pulse::run_pulse(cx), crate::home::ascii_mark::run_mark(cx)];
        let layout = saved_layout::load();
        let mut this = Self {
            hub,
            snapshot: Snapshot::default(),
            shown: Shown::default(),
            hub_read: Default::default(),
            nav: NavHistory::default(),
            tabs: layout.tabs.clone(),
            show_sidebar: layout.show_sidebar,
            show_right_panel: layout.show_right_panel,
            sidebar: SidebarState::new(layout.sidebar_tab),
            brought_back: layout.brought_back.clone(),
            snoozed: layout.snoozed.clone(),
            home_project: None,
            home_draft: Default::default(),
            home_worktree: false,
            composer,
            attached: Vec::new(),
            suggest: Default::default(),
            access_menu: AccessMenu::new(window, cx),
            composer_row_width: Default::default(),
            drafts: HashMap::new(),
            timeline: Timeline::new(),
            open_groups: HashMap::new(),
            open_steps: HashSet::new(),
            restore: None,
            went_back: None,
            review: ReviewState::new(layout.side_by_side, window, cx),
            pull_request: PullRequestState::new(window, cx),
            inbox: InboxState::new(window, cx),
            history: HistoryState::new(window, cx),
            quick_switch: None,
            mark: AsciiMark::default(),
            branches: Branches::default(),
            regions: Regions::new(cx),
            frame: 0,
            window_active: window.is_window_active(),
            focus_handle: cx.focus_handle(),
            saved_layout: layout.clone(),
            _subscriptions: subscriptions,
            _tasks: tasks,
        };
        animation_gate::set_window_active(window_id, this.window_active);
        this.refresh_from_hub(cx);
        if let Some(thread_id) = layout.shown_thread.filter(|thread_id| this.tabs.contains(thread_id)) {
            this.go_to(Page::Thread(thread_id), window, cx);
        }
        this
    }

    fn on_composer_event(&mut self, _: &Entity<TextareaState>, event: &InputEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            // Enter: at the agent's next step. Ctrl+Enter: after this turn.
            InputEvent::PressEnter { shift: false, secondary } => {
                if !self.pick_suggestion(window, cx) {
                    self.send_from_composer(*secondary, window, cx);
                }
            }
            InputEvent::Change => {
                self.mark.note_typing();
                self.update_suggestions(cx);
                self.redraw(Region::Frame, cx);
            }
            _ => {}
        }
    }

    /// Marks move and pull requests are watched only while a Mirai window is in front.
    fn on_activation(&mut self, active: bool, window_id: WindowId, cx: &mut Context<Self>) {
        self.window_active = active;
        animation_gate::set_window_active(window_id, active);
        self.hub.send(HubCall::SetPrWatchActive { active: animation_gate::window_active() });
        if active {
            self.refresh_from_hub(cx);
        }
    }
}

impl Focusable for MmwmWindow {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}
