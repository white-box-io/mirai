use super::*;
use find::FindMatch;

const URL_STARTS: [&str; 2] = ["https://", "http://"];
const URL_STOP_CHARS: &str = "<>\"'`";
const URL_TRAILING_CHARS: &str = ".,;:!?)]}'\"";

/// The url under `column` in a row of text: (first column, one past last column, url).
pub(super) fn url_at(row: &str, column: usize) -> Option<(usize, usize, String)> {
    let characters: Vec<char> = row.chars().collect();
    let mut start = 0;
    while start < characters.len() {
        if characters[start].is_whitespace() {
            start += 1;
            continue;
        }
        let token_end = url_end(&characters, start);
        if let Some(url_start) = url_start_in(&characters[start..token_end]) {
            let (from, to) = (start + url_start, trim_trailing(&characters, start + url_start, token_end));
            if column >= from && column < to {
                return Some((from, to, characters[from..to].iter().collect()));
            }
        }
        start = token_end.max(start + 1);
    }
    None
}

fn url_end(characters: &[char], start: usize) -> usize {
    let mut end = start;
    while end < characters.len() && !characters[end].is_whitespace() && !URL_STOP_CHARS.contains(characters[end]) {
        end += 1;
    }
    end.max(start + 1)
}

fn url_start_in(token: &[char]) -> Option<usize> {
    let text: String = token.iter().collect();
    URL_STARTS.iter().filter_map(|prefix| text.find(prefix)).min().map(|byte| text[..byte].chars().count())
}

fn trim_trailing(characters: &[char], from: usize, mut end: usize) -> usize {
    while end > from && URL_TRAILING_CHARS.contains(characters[end - 1]) {
        end -= 1;
    }
    end
}

impl TerminalView {
    /// One grid row as text, one char per column.
    pub(super) fn row_text(&self, line: i32) -> String {
        let term = self.term.lock();
        let grid = term.grid();
        if line < -(grid.history_size() as i32) || line >= grid.screen_lines() as i32 {
            return String::new();
        }
        let row = &grid[Line(line)];
        (0..grid.columns())
            .map(|column| {
                let cell = &row[Column(column)];
                if cell.c == '\0' || cell.flags.contains(Flags::WIDE_CHAR_SPACER) { ' ' } else { cell.c }
            })
            .collect()
    }

    pub(super) fn link_at(&self, position: Point<Pixels>) -> Option<(FindMatch, String)> {
        let (point, _) = self.grid_point(position);
        let (start, end, url) = url_at(&self.row_text(point.line.0), point.column.0)?;
        Some((FindMatch { line: point.line.0, start, end }, url))
    }

    pub(super) fn open_link_at(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        let Some((_, url)) = self.link_at(position) else { return false };
        cx.open_url(&url);
        true
    }

    pub(super) fn update_link_hover(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let hovered = if event.modifiers.control { self.link_at(event.position).map(|(span, _)| span) } else { None };
        if hovered != self.hover_link {
            self.hover_link = hovered;
            cx.notify();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn finds_url_under_column() {
        let row = "see https://example.com/a?b=1, ok";
        let (start, end, url) = url_at(row, 10).unwrap();
        assert_eq!((start, end), (4, 29));
        assert_eq!(url, "https://example.com/a?b=1");
    }

    #[::core::prelude::v1::test]
    fn no_url_outside_the_link() {
        assert!(url_at("see https://example.com ok", 1).is_none());
        assert!(url_at("see https://example.com ok", 24).is_none());
        assert!(url_at("plain text only", 3).is_none());
    }

    #[::core::prelude::v1::test]
    fn wrapped_in_parentheses_or_quotes() {
        assert_eq!(url_at("(http://a.io/x)", 5).unwrap().2, "http://a.io/x");
        assert_eq!(url_at("open \"http://a.io\" now", 8).unwrap().2, "http://a.io");
    }
}
