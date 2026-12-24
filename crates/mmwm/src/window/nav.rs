//! What the window shows, and the back / forward history of the title bar arrows.

/// The middle card's page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Page {
    /// New thread: ASCII mark, heading, project picker and composer.
    Home,
    Thread(String),
    /// The thread's changed files.
    Review(String),
    /// Failed checks and comments of the thread's pull request.
    PullRequest(String),
    NeedsYou,
    History,
}

impl Page {
    pub fn thread_id(&self) -> Option<&str> {
        match self {
            Page::Thread(thread_id) | Page::Review(thread_id) | Page::PullRequest(thread_id) => Some(thread_id),
            _ => None,
        }
    }
}

const KEPT_PAGES: usize = 50;

/// Pages visited before and after the current one, like a browser.
#[derive(Debug)]
pub struct NavHistory {
    current: Page,
    back: Vec<Page>,
    forward: Vec<Page>,
}

impl Default for NavHistory {
    fn default() -> Self {
        Self { current: Page::Home, back: Vec::new(), forward: Vec::new() }
    }
}

impl NavHistory {
    pub fn current(&self) -> &Page {
        &self.current
    }

    /// Goes to a page; the forward list is dropped. Going to the page already shown changes nothing.
    pub fn go(&mut self, page: Page) {
        if page == self.current {
            return;
        }
        self.back.push(std::mem::replace(&mut self.current, page));
        if self.back.len() > KEPT_PAGES {
            self.back.remove(0);
        }
        self.forward.clear();
    }

    pub fn can_go_back(&self) -> bool {
        !self.back.is_empty()
    }

    pub fn can_go_forward(&self) -> bool {
        !self.forward.is_empty()
    }

    pub fn back(&mut self) {
        if let Some(page) = self.back.pop() {
            self.forward.push(std::mem::replace(&mut self.current, page));
        }
    }

    pub fn forward(&mut self) {
        if let Some(page) = self.forward.pop() {
            self.back.push(std::mem::replace(&mut self.current, page));
        }
    }

    /// A thread that no longer exists leaves the history; the page falls back to Home when it was shown.
    pub fn forget_thread(&mut self, thread_id: &str) {
        let gone = |page: &Page| page.thread_id() == Some(thread_id);
        self.back.retain(|page| !gone(page));
        self.forward.retain(|page| !gone(page));
        if gone(&self.current) {
            self.current = Page::Home;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn back_and_forward_walk_the_pages() {
        let mut history = NavHistory::default();
        history.go(Page::Thread("a".into()));
        history.go(Page::NeedsYou);
        history.back();
        assert_eq!(history.current(), &Page::Thread("a".into()));
        history.forward();
        assert_eq!(history.current(), &Page::NeedsYou);
        history.back();
        history.go(Page::History);
        assert!(!history.can_go_forward());
    }

    #[test]
    fn a_deleted_thread_leaves_the_history() {
        let mut history = NavHistory::default();
        history.go(Page::Thread("a".into()));
        history.forget_thread("a");
        assert_eq!(history.current(), &Page::Home);
        assert!(history.can_go_back());
        history.back();
        assert_eq!(history.current(), &Page::Home);
    }
}
