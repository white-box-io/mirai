use super::*;

/// Settings is not restored: a start always lands on real work.
pub(super) fn page_name(page: Page) -> &'static str {
    match page {
        Page::Usage => "usage",
        Page::Database => "database",
        Page::Todo => "todo",
        Page::Git => "git",
        Page::Brain => "brain",
        Page::Thread | Page::Extensions | Page::Settings(_) | Page::ExtPanel(_) => "thread",
    }
}

pub(super) fn page_from_name(name: &str) -> Page {
    match name {
        "usage" => Page::Usage,
        "database" => Page::Database,
        "todo" => Page::Todo,
        "git" => Page::Git,
        "brain" => Page::Brain,
        _ => Page::Thread,
    }
}
