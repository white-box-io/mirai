//! History: every thread, archived ones too, by day. A tab and a project narrow it; typing searches the titles at
//! once and every word said in the threads a moment later, away from the drawing thread.

mod page;
mod rows;

use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;

use crate::MmwmWindow;
use crate::window::regions::Region;
use rows::{HistoryFilter, HistoryRow, history_rows, thread_match};

const SEARCH_DELAY: Duration = Duration::from_millis(220);
/// Shorter words match nearly everything, so only titles are searched for them.
const SEARCH_FROM: usize = 3;

pub struct HistoryState {
    pub search: Entity<InputState>,
    filter: HistoryFilter,
    /// The folder of the only project shown; None = all.
    project: Option<String>,
    rows: Rc<Vec<HistoryRow>>,
    /// Threads whose messages hold the searched words, with the line around them.
    found: HashMap<String, String>,
    _search_task: Option<Task<()>>,
    _subscription: Subscription,
}

impl HistoryState {
    pub fn new(window: &mut Window, cx: &mut Context<MmwmWindow>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search titles and every word in your threads"));
        let subscription = cx.subscribe(&search, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.search_history(cx);
            }
        });
        Self { search, filter: HistoryFilter::All, project: None, rows: Rc::default(), found: HashMap::new(), _search_task: None, _subscription: subscription }
    }
}

impl MmwmWindow {
    pub(crate) fn focus_history_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.refresh_history(cx);
        self.history.search.update(cx, |search, cx| search.focus(window, cx));
    }

    fn history_query(&self, cx: &App) -> String {
        self.history.search.read(cx).value().trim().to_lowercase()
    }

    /// Lists the rows again from the snapshot.
    pub(crate) fn refresh_history(&mut self, cx: &mut Context<Self>) {
        let query = self.history_query(cx);
        self.history.rows = Rc::new(history_rows(&self.snapshot, self.history.filter, self.history.project.as_deref(), &query, &self.history.found));
        self.redraw(Region::Page, cx);
    }

    fn search_history(&mut self, cx: &mut Context<Self>) {
        self.history.found.clear();
        self.refresh_history(cx);
        let query = self.history_query(cx);
        if query.chars().count() < SEARCH_FROM {
            self.history._search_task = None;
            return;
        }
        let hub = self.hub.clone();
        let thread_ids: Vec<String> = self.snapshot.threads().chain(self.snapshot.archived_threads()).map(|row| row.id.clone()).collect();
        // Typing on replaces the task, which stops the search before it.
        self.history._search_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SEARCH_DELAY).await;
            let search = cx.background_executor().spawn(async move {
                // One thread per lock, so the app never waits on a long search.
                let found = thread_ids.into_iter().filter_map(|thread_id| {
                    let line = hub.read().thread(&thread_id).and_then(|thread| thread_match(thread, &query))?;
                    Some((thread_id, line))
                });
                found.collect::<HashMap<String, String>>()
            });
            let found = search.await;
            let _ = this.update(cx, |this, cx| {
                this.history.found = found;
                this.refresh_history(cx);
            });
        }));
    }
}
