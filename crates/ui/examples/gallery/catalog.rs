//! The list of gallery pieces: a name, a group, a one-line note, search words and how to draw it.

use gpui_kit::component::input::{InputState, TextareaState};
use gpui_kit::component::select::{SearchableVec, SelectState};
use gpui_kit::component::slider::SliderState;
use gpui_kit::*;

pub type Draw = fn(&Shared, &mut Window, &mut App) -> AnyElement;

/// State some pieces need to stay alive between frames (inputs, slider, select).
pub struct Shared {
    pub name_input: Entity<InputState>,
    pub search_input: Entity<InputState>,
    pub slider: Entity<SliderState>,
    pub select: Entity<SelectState<SearchableVec<String>>>,
    pub composer_text: Entity<TextareaState>,
}

impl Shared {
    pub fn new(window: &mut Window, cx: &mut App) -> Self {
        let name_input = cx.new(|cx| InputState::new(window, cx).placeholder("Type a name..."));
        let search_input = cx.new(|cx| InputState::new(window, cx).placeholder("Search files..."));
        let slider = cx.new(|_| SliderState::new().min(0.).max(100.).step(1.).default_value(40.));
        let databases = vec!["example_crm".to_string(), "mirai_local".to_string(), "staging".to_string()];
        let select = cx.new(|cx| SelectState::new(SearchableVec::new(databases), None, window, cx).searchable(true));
        let composer_text = cx.new(|cx| TextareaState::new(window, cx).rows(2).placeholder("Message the agent... (@ for files)"));
        Self { name_input, search_input, slider, select, composer_text }
    }
}

pub struct Piece {
    pub name: &'static str,
    pub group: &'static str,
    pub note: &'static str,
    pub search_words: &'static str,
    pub wide: bool,
    pub draw: Draw,
}

impl Piece {
    pub fn new(name: &'static str, group: &'static str, note: &'static str, draw: Draw) -> Self {
        Self { name, group, note, search_words: "", wide: false, draw }
    }

    pub fn wide(mut self) -> Self {
        self.wide = true;
        self
    }

    pub fn search_words(mut self, words: &'static str) -> Self {
        self.search_words = words;
        self
    }
}

pub fn all_pieces() -> Vec<Piece> {
    let mut pieces = crate::pieces::buttons::pieces();
    pieces.extend(crate::pieces::controls::pieces());
    pieces.extend(crate::pieces::overlays::pieces());
    pieces.extend(crate::pieces::display::pieces());
    pieces.extend(crate::pieces::chat::pieces());
    pieces.extend(crate::pieces::team::pieces());
    pieces.extend(crate::pieces::composer::pieces());
    pieces.extend(crate::pieces::shell::pieces());
    pieces.extend(crate::pieces::mirai_kit::pieces());
    pieces.extend(crate::pieces::old_kit::pieces());
    pieces
}

/// Every typed word must appear in the piece's name, group, note or search words.
pub fn piece_matches(piece: &Piece, query: &str) -> bool {
    let haystack = format!("{} {} {} {}", piece.name, piece.group, piece.note, piece.search_words).to_lowercase();
    query.split_whitespace().all(|word| haystack.contains(word))
}
