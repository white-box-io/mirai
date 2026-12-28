use super::*;
use std::time::Instant;

const QUERY_TIMEOUT: Duration = Duration::from_secs(1);

#[derive(Default)]
pub struct TypeToFind {
    query: String,
    last_key_at: Option<Instant>,
}

impl TypeToFind {
    pub fn push_char(&mut self, character: char, now: Instant) {
        self.refresh(now);
        self.query.push(character);
        self.last_key_at = Some(now);
    }

    pub fn pop_char(&mut self, now: Instant) {
        self.refresh(now);
        self.query.pop();
        self.last_key_at = if self.query.is_empty() { None } else { Some(now) };
    }

    pub fn clear(&mut self) {
        self.query.clear();
        self.last_key_at = None;
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    pub fn visible_query(&self, now: Instant) -> Option<&str> {
        if self.query.is_empty() || self.is_expired(now) {
            return None;
        }
        Some(&self.query)
    }

    fn refresh(&mut self, now: Instant) {
        if self.is_expired(now) {
            self.clear();
        }
    }

    fn is_expired(&self, now: Instant) -> bool {
        self.last_key_at.is_some_and(|last| now.duration_since(last) > QUERY_TIMEOUT)
    }
}

/// The first name from `start` (wrapping) that starts with `query`, else that contains it.
pub fn find_match(names: &[String], start: usize, query: &str) -> Option<usize> {
    let needle = query.to_lowercase();
    if needle.is_empty() || names.is_empty() {
        return None;
    }
    first_match_from(names, start, |name| name.starts_with(&needle))
        .or_else(|| first_match_from(names, start, |name| name.contains(&needle)))
}

fn first_match_from(names: &[String], start: usize, is_match: impl Fn(&str) -> bool) -> Option<usize> {
    let count = names.len();
    (0..count).map(|offset| (start + offset) % count).find(|&index| is_match(&names[index].to_lowercase()))
}

fn printable_char(event: &KeyDownEvent) -> Option<char> {
    let modifiers = &event.keystroke.modifiers;
    if modifiers.control || modifiers.alt || modifiers.platform {
        return None;
    }
    let mut characters = event.keystroke.key_char.as_deref()?.chars();
    let character = characters.next()?;
    let is_plain = characters.next().is_none();
    (is_plain && (character.is_alphanumeric() || matches!(character, '.' | '-' | '_'))).then_some(character)
}

impl ProjectPanel {
    pub(super) fn type_to_find_on_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.pending.is_some() {
            return;
        }
        let now = Instant::now();
        if event.keystroke.key == "escape" {
            self.type_to_find.clear();
            cx.notify();
            return;
        }
        if event.keystroke.key == "backspace" && !self.type_to_find.query().is_empty() {
            self.type_to_find.pop_char(now);
            cx.notify();
            return;
        }
        let Some(character) = printable_char(event) else { return };
        self.type_to_find.push_char(character, now);
        self.select_type_to_find_match(cx);
        cx.notify();
    }

    fn select_type_to_find_match(&mut self, cx: &mut Context<Self>) {
        let names: Vec<String> = self.entries.iter().map(|entry| name_of(&entry.path)).collect();
        let start = self.selected_index().unwrap_or(0);
        if let Some(index) = find_match(&names, start, self.type_to_find.query()) {
            self.select_index(index, cx);
        }
    }

    pub(super) fn render_type_to_find_chip(&self, cx: &App) -> Option<Div> {
        let query = self.type_to_find.visible_query(Instant::now())?;
        let theme = cx.theme();
        Some(
            div()
                .absolute()
                .top(px(4.))
                .right(px(8.))
                .px(px(6.))
                .py(px(2.))
                .rounded(ui::kit::scale::radius_none())
                .bg(theme.muted)
                .text_size(ui::kit::tokens::text_ui_sm(cx))
                .child(query.to_string()),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::find_match;

    fn names(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    #[::core::prelude::v1::test]
    fn prefix_match_finds_first_row_starting_with_query() {
        let items = names(&["alpha.rs", "beta.rs", "bench.rs"]);
        assert_eq!(find_match(&items, 0, "be"), Some(1));
    }

    #[::core::prelude::v1::test]
    fn search_wraps_around_to_rows_before_start() {
        let items = names(&["beta.rs", "alpha.rs", "gamma.rs"]);
        assert_eq!(find_match(&items, 2, "be"), Some(0));
    }

    #[::core::prelude::v1::test]
    fn search_starts_at_current_row() {
        let items = names(&["beta.rs", "alpha.rs", "bench.rs"]);
        assert_eq!(find_match(&items, 0, "be"), Some(0));
        assert_eq!(find_match(&items, 2, "be"), Some(2));
    }

    #[::core::prelude::v1::test]
    fn contains_is_used_when_no_prefix_matches() {
        let items = names(&["alpha.rs", "mod_utils.rs"]);
        assert_eq!(find_match(&items, 0, "utils"), Some(1));
    }

    #[::core::prelude::v1::test]
    fn matching_ignores_case() {
        let items = names(&["README.md", "Cargo.toml"]);
        assert_eq!(find_match(&items, 0, "cargo"), Some(1));
        assert_eq!(find_match(&items, 0, "READ"), Some(0));
    }

    #[::core::prelude::v1::test]
    fn no_match_returns_none() {
        let items = names(&["alpha.rs", "beta.rs"]);
        assert_eq!(find_match(&items, 0, "zeta"), None);
    }

    #[::core::prelude::v1::test]
    fn empty_query_or_list_returns_none() {
        let items = names(&["alpha.rs"]);
        assert_eq!(find_match(&items, 0, ""), None);
        assert_eq!(find_match(&[], 0, "a"), None);
    }
}
