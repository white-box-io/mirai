//! The mmwm window: its state, the hub watch and navigation. Drawing is in `render.rs`.

pub mod actions;
mod hub_watch;
pub mod nav;
mod render;
mod tabs;
mod title_bar;
mod unread;

use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::*;
use hub::HubHandle;

use crate::data::snapshot::Snapshot;
use crate::home::ascii_mark::AsciiMark;
use crate::quick_switch::QuickSwitch;
use crate::thread::timeline::Timeline;
use nav::{NavHistory, Page};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RightTab {
    Details,
    Review,
}

pub struct MmwmWindow {
    pub(crate) hub: HubHandle,
    pub(crate) snapshot: Snapshot,
    pub(crate) nav: NavHistory,
    pub(crate) show_sidebar: bool,
    pub(crate) show_right_panel: bool,
    pub(crate) right_tab: RightTab,
    /// Folder the Home page starts a new chat in; None = the hub's working folder.
    pub(crate) home_project: Option<String>,
    /// Account the Home page starts a new chat on; None = the default account.
    pub(crate) home_agent: Option<String>,
    /// Home: the next thread gets a worktree of its own (picked each time; off by default).
    pub(crate) home_worktree: bool,
    pub(crate) composer: Entity<TextareaState>,
    /// The `/` commands and `@` files lists above the composer.
    pub(crate) suggest: crate::composer::Suggest,
    /// Unsent text per composer page (thread id, or "" for Home), so a draft stays with its thread.
    drafts: std::collections::HashMap<String, String>,
    pub(crate) timeline: Timeline,
    /// Step groups you opened or closed ("thread:key"); the rest follow running (open) or done (closed).
    pub(crate) open_groups: std::collections::HashMap<String, bool>,
    /// Steps opened to show their IN/OUT or diff (tool call ids).
    pub(crate) open_steps: std::collections::HashSet<String>,
    /// Review tab: the file shown, and the note for the worker.
    pub(crate) review_file: Option<String>,
    pub(crate) review_note: Entity<InputState>,
    /// Review tab: line notes, Commit and PR, and what was read for them in the background.
    pub(crate) review: crate::right_panel::ReviewState,
    /// The sidebar thread under the mouse, for its hover card.
    pub(crate) hovered_thread: Option<String>,
    /// The row whose hover card shows: set once the mouse has rested on it for a moment.
    pub(crate) hover_card_for: Option<String>,
    /// Open threads, in tab order.
    pub(crate) tabs: Vec<String>,
    /// Turns each thread had when last seen, and the threads that finished one since.
    seen_turns: std::collections::HashMap<String, usize>,
    pub(crate) unread: std::collections::HashSet<String>,
    pub(crate) quick_switch: Option<QuickSwitch>,
    pub(crate) mark: AsciiMark,
    pub(crate) focus_handle: FocusHandle,
    _subscriptions: Vec<Subscription>,
    _tasks: Vec<Task<()>>,
}

impl MmwmWindow {
    pub fn new(hub: HubHandle, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let composer = cx.new(|cx| TextareaState::new(window, cx).auto_grow(1, 10).submit_on_enter(true).placeholder("Ask anything, @ to mention, / for actions"));
        let review_note = cx.new(|cx| InputState::new(window, cx).placeholder("Note for the worker (optional)"));
        let subscriptions = vec![cx.subscribe_in(&composer, window, |this, _, event: &InputEvent, window, cx| match event {
            InputEvent::PressEnter { shift: false, .. } => {
                if !this.pick_suggestion(window, cx) {
                    this.send_from_composer(window, cx);
                }
            }
            InputEvent::Change => {
                this.mark.note_typing();
                this.update_suggestions(cx);
                cx.notify();
            }
            _ => {}
        })];
        let review = crate::right_panel::ReviewState::new(window, cx);
        let snapshot = Snapshot::read(&hub.read());
        let tasks = vec![hub_watch::watch_hub(hub.clone(), cx), crate::home::ascii_mark::run_mark(cx)];
        Self {
            hub,
            snapshot,
            nav: NavHistory::default(),
            show_sidebar: true,
            show_right_panel: true,
            right_tab: RightTab::Details,
            home_project: None,
            home_agent: None,
            home_worktree: false,
            composer,
            suggest: Default::default(),
            drafts: std::collections::HashMap::new(),
            timeline: Timeline::new(),
            open_groups: std::collections::HashMap::new(),
            open_steps: std::collections::HashSet::new(),
            review_file: None,
            review_note,
            review,
            hovered_thread: None,
            hover_card_for: None,
            tabs: Vec::new(),
            seen_turns: std::collections::HashMap::new(),
            unread: std::collections::HashSet::new(),
            quick_switch: None,
            mark: AsciiMark::default(),
            focus_handle: cx.focus_handle(),
            _subscriptions: subscriptions,
            _tasks: tasks,
        }
    }

    pub(crate) fn page(&self) -> &Page {
        self.nav.current()
    }

    pub(crate) fn go_to(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        let before = draft_key(self.page());
        self.nav.go(page);
        self.after_page_change(before, window, cx);
    }

    pub(crate) fn go_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let before = draft_key(self.page());
        self.nav.back();
        self.after_page_change(before, window, cx);
    }

    pub(crate) fn go_forward(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let before = draft_key(self.page());
        self.nav.forward();
        self.after_page_change(before, window, cx);
    }

    /// Keeps the box text for the page left and shows the draft of the page shown now.
    fn switch_draft(&mut self, before: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let after = draft_key(self.page());
        if before == after {
            return;
        }
        if let Some(before) = before {
            let text = self.composer.read(cx).value().to_string();
            if text.trim().is_empty() {
                self.drafts.remove(&before);
            } else {
                self.drafts.insert(before, text);
            }
        }
        if let Some(after) = after {
            let draft = self.drafts.remove(&after).unwrap_or_default();
            self.composer.update(cx, |composer, cx| composer.set_value(draft, window, cx));
        }
    }

    fn after_page_change(&mut self, before: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.switch_draft(before, window, cx);
        self.quick_switch = None;
        self.review_file = None;
        self.review.reset();
        let shown = self.page().thread_id().map(String::from);
        if let Some(thread_id) = &shown {
            self.warm_thread(thread_id);
            self.remember_tab(thread_id);
        }
        self.timeline.show(shown.as_deref());
        self.sync_timeline();
        self.refresh_unread();
        if matches!(self.page(), Page::Home | Page::Thread(_)) {
            self.focus_composer(window, cx);
        }
        cx.notify();
    }

    pub(crate) fn open_thread(&mut self, thread_id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.go_to(Page::Thread(thread_id), window, cx);
    }

    /// Home with an empty composer, in `folder` when given.
    pub(crate) fn new_chat(&mut self, folder: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        if folder.is_some() {
            self.home_project = folder;
        }
        self.go_to(Page::Home, window, cx);
    }

    pub(crate) fn focus_composer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.composer.update(cx, |composer, cx| composer.focus(window, cx));
    }

    /// Opens a thread's session ahead of time, so its models and modes are there for the pickers.
    fn warm_thread(&self, thread_id: &str) {
        let needs_session = self.hub.read().thread(thread_id).is_some_and(|thread| thread.session_id.is_none() && !thread.session_opening);
        if needs_session {
            self.hub.send(hub::HubCall::ThreadWarm { thread_id: thread_id.to_string() });
        }
    }

    /// The folder the shown page is about: the thread's, else the Home pick, else the hub's working folder.
    /// Locks the hub: with the hub already locked, call `folder_in` instead, or the window freezes.
    pub(crate) fn current_folder(&self) -> String {
        self.folder_in(&self.hub.read())
    }

    pub(crate) fn folder_in(&self, hub: &hub::Hub) -> String {
        if let Some(thread) = self.page().thread_id().and_then(|thread_id| hub.thread(thread_id)) {
            return thread.cwd.clone();
        }
        self.home_project.clone().unwrap_or_else(|| hub.working_folder.clone())
    }

    /// "Open IDE": the main window on this project and thread.
    pub(crate) fn open_ide(&mut self, cx: &mut Context<Self>) {
        let thread_id = self.page().thread_id().map(String::from);
        let folder = Some(self.current_folder()).filter(|folder| !folder.is_empty());
        cx.defer(move |cx| crate::open_ide(folder, thread_id, cx));
    }

    pub(crate) fn sync_timeline(&mut self) {
        let hub = self.hub.read();
        self.timeline.sync(&hub);
    }
}

/// The draft a page's composer keeps: a thread's own, "" for Home; pages without a composer keep none.
fn draft_key(page: &Page) -> Option<String> {
    match page {
        Page::Home => Some(String::new()),
        Page::Thread(thread_id) => Some(thread_id.clone()),
        Page::NeedsYou | Page::History => None,
    }
}

impl Focusable for MmwmWindow {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}
