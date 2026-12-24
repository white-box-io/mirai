//! A post's text, with file paths turned into chips (20 high, radius 4, file icon + mono path:line).
//! Click opens the file; Ctrl+click opens it beside. Only paths with a folder and an extension become chips, so
//! "session.ts" in a sentence or an API route like /auth/refresh stays text.

use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::*;
use ui::kit::team_pieces::team_tones;

use super::icon;
use crate::MiraiWindow;

/// One piece of a post: plain words, or a file path to show as a chip.
#[derive(Debug, PartialEq)]
pub(super) enum Piece {
    Word(String),
    File(String),
}

/// The token with quotes, brackets and sentence punctuation around it taken off.
fn trimmed(token: &str) -> &str {
    token.trim_matches(|ch: char| matches!(ch, '"' | '\'' | '`' | '(' | ')' | '[' | ']' | '<' | '>' | ',' | ';')).trim_end_matches(['.', ':', '!', '?'])
}

/// "auth/session.ts:42" -> true; "session.ts", "/auth/refresh", "https://x.io/a.js", "1.5" -> false.
pub(super) fn looks_like_file(token: &str) -> bool {
    if token.contains("://") || !(token.contains('/') || token.contains('\\')) {
        return false;
    }
    let mut without_line = token;
    while let Some((head, tail)) = without_line.rsplit_once(':') {
        if tail.is_empty() || !tail.chars().all(|ch| ch.is_ascii_digit()) {
            break;
        }
        without_line = head;
    }
    let last = without_line.rsplit(['/', '\\']).next().unwrap_or_default();
    let Some((stem, extension)) = last.rsplit_once('.') else { return false };
    !stem.is_empty() && (1..=6).contains(&extension.len()) && extension.chars().all(|ch| ch.is_ascii_alphanumeric()) && extension.chars().any(|ch| ch.is_ascii_alphabetic())
}

pub(super) fn pieces(text: &str) -> Vec<Piece> {
    text.split_whitespace()
        .map(|token| {
            let core = trimmed(token);
            if looks_like_file(core) { Piece::File(core.to_string()) } else { Piece::Word(token.to_string()) }
        })
        .collect()
}

impl MiraiWindow {
    pub(super) fn render_post_body(&self, text: &str, post_id: u64, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let body = |content: Div| content.text_size(ui::kit::scale::TypeStyle::Title.size(cx)).font_weight(FontWeight::MEDIUM).text_color(theme.foreground);
        let pieces = pieces(text);
        if !pieces.iter().any(|piece| matches!(piece, Piece::File(_))) {
            return body(div()).child(text.to_string()).into_any_element();
        }
        let mut row = body(h_flex()).flex_wrap().items_center().gap_x(px(4.)).gap_y(px(4.));
        for (index, piece) in pieces.into_iter().enumerate() {
            row = match piece {
                Piece::Word(word) => row.child(div().child(word)),
                Piece::File(path) => row.child(self.file_chip(SharedString::from(format!("team-chip-{post_id}-{index}")), path, cx)),
            };
        }
        row.into_any_element()
    }

    /// A file chip; the hover tip says how to open it beside.
    pub(super) fn file_chip(&self, id: SharedString, path: String, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = cx.theme().clone();
        let tones = team_tones(cx);
        let label = path.clone();
        h_flex()
            .id(id)
            .h(px(20.))
            .px(px(6.))
            .gap(px(4.))
            .items_center()
            .rounded(ui::kit::tokens::radius_md())
            .bg(tones.track)
            .cursor_pointer()
            .hover(|style| style.bg(tones.line))
            .child(icon("file", 12., theme.muted_foreground))
            .child(div().font_family(theme.mono_font_family.clone()).text_size(ui::kit::scale::TypeStyle::Small.size(cx)).text_color(theme.foreground).child(label))
            .tooltip(|window, cx| Tooltip::new("Click to open · Ctrl+click opens beside").build(window, cx))
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| this.open_room_file(&path, event.modifiers().control, window, cx)))
    }

    /// Opens a file named in the room; `beside` splits the editor first.
    pub(super) fn open_room_file(&mut self, path: &str, beside: bool, window: &mut Window, cx: &mut Context<Self>) {
        if beside {
            self.split_editor(editor_pane::SplitDirection::Right, cx);
        }
        self.open_reference(path, window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[core::prelude::v1::test]
    fn only_paths_with_a_folder_and_an_extension_are_files() {
        assert!(looks_like_file("auth/session.ts:42"));
        assert!(looks_like_file("src\\ui\\button.css"));
        assert!(!looks_like_file("session.ts"));
        assert!(!looks_like_file("/auth/refresh"));
        assert!(!looks_like_file("https://x.io/a.js"));
        assert!(!looks_like_file("and/or"));
    }

    #[core::prelude::v1::test]
    fn punctuation_around_a_path_stays_off_the_chip() {
        assert_eq!(pieces("see (auth/refresh.ts), then"), vec![Piece::Word("see".into()), Piece::File("auth/refresh.ts".into()), Piece::Word("then".into())]);
        assert_eq!(pieces("login/remember.tsx:18."), vec![Piece::File("login/remember.tsx:18".into())]);
    }
}
