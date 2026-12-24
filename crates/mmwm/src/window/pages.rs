//! Going from page to page: the draft stays with the page it was typed on, the chat list starts at its end, and
//! the thread's session opens ahead of time.

use gpui_kit::*;
use hub::HubCall;

use super::MmwmWindow;
use super::nav::Page;
use crate::composer::Draft;

/// The draft a page's composer keeps: a thread's own, "" for Home; pages without a composer keep none.
fn draft_key(page: &Page) -> Option<String> {
    match page {
        Page::Home => Some(String::new()),
        Page::Thread(thread_id) => Some(thread_id.clone()),
        Page::Review(_) | Page::PullRequest(_) | Page::NeedsYou | Page::History => None,
    }
}

impl MmwmWindow {
    pub(crate) fn page(&self) -> &Page {
        self.nav.current()
    }

    pub(crate) fn go_to(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        let before = self.page().clone();
        self.nav.go(page);
        self.after_page_change(before, window, cx);
    }

    pub(crate) fn go_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let before = self.page().clone();
        self.nav.back();
        self.after_page_change(before, window, cx);
    }

    pub(crate) fn go_forward(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let before = self.page().clone();
        self.nav.forward();
        self.after_page_change(before, window, cx);
    }

    /// Keeps the message of the page left and shows the one of the page shown now.
    fn switch_draft(&mut self, before: &Page, window: &mut Window, cx: &mut Context<Self>) {
        let (before, after) = (draft_key(before), draft_key(self.page()));
        if before == after {
            return;
        }
        if let Some(before) = before {
            let draft = Draft { text: self.composer.read(cx).value().to_string(), files: std::mem::take(&mut self.attached) };
            if draft.is_empty() {
                self.drafts.remove(&before);
            } else {
                self.drafts.insert(before, draft);
            }
        }
        if let Some(after) = after {
            let draft = self.drafts.remove(&after).unwrap_or_default();
            self.attached = draft.files;
            self.composer.update(cx, |composer, cx| composer.set_value(draft.text, window, cx));
        }
    }

    fn after_page_change(&mut self, before: Page, window: &mut Window, cx: &mut Context<Self>) {
        self.switch_draft(&before, window, cx);
        self.quick_switch = None;
        self.restore = None;
        self.access_menu.open = false;
        let thread_id = self.page().thread_id().map(String::from);
        if before.thread_id() != thread_id.as_deref() {
            self.review.reset();
            self.pull_request.reset();
        }
        if let Some(thread_id) = &thread_id {
            self.warm_thread(thread_id);
            self.remember_tab(thread_id);
        }
        self.timeline.show(thread_id.as_deref());
        self.refresh_from_hub(cx);
        match self.page() {
            Page::Home | Page::Thread(_) => self.focus_composer(window, cx),
            Page::PullRequest(_) => self.load_pull_request(cx),
            Page::History => self.focus_history_search(window, cx),
            Page::Review(_) | Page::NeedsYou => self.focus_handle.focus(window, cx),
        }
        self.save_layout(cx);
        cx.notify();
    }

    pub(crate) fn open_thread(&mut self, thread_id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.go_to(Page::Thread(thread_id), window, cx);
    }

    /// Home with its own draft, in `folder` when given.
    pub(crate) fn new_chat(&mut self, folder: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        if folder.is_some() {
            self.home_project = folder;
        }
        self.go_to(Page::Home, window, cx);
    }

    pub(crate) fn focus_composer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.composer.update(cx, |composer, cx| composer.focus(window, cx));
    }

    /// Opens a thread's session ahead of time, so its models are there for the picker.
    fn warm_thread(&self, thread_id: &str) {
        let needs_session = self.hub.read().thread(thread_id).is_some_and(|thread| thread.session_id.is_none() && !thread.session_opening);
        if needs_session {
            self.hub.send(HubCall::ThreadWarm { thread_id: thread_id.to_string() });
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

    pub(crate) fn show_notice(&self, text: impl Into<String>) {
        self.hub.read().notice.replace(text.into());
    }
}
