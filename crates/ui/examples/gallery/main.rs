//! Mirai's UI gallery: every piece in its own labelled box, with search, theme and light/dark.
//! It starts with the same `init_look` and assets as Mirai, so pieces look exactly as in the app.
//! Run: cargo run -p ui --example gallery [-- light]. Rebuild on save: pwsh -File scripts/gallery-watch.ps1

mod catalog;
mod pieces;
mod theme_menu;
mod tile;

use catalog::{Piece, Shared, all_pieces, piece_matches};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::*;

pub struct Gallery {
    pub dark: bool,
    pub dark_theme: String,
    pub light_theme: String,
    pub theme_menu_open: bool,
    filter: Entity<InputState>,
    shared: Shared,
    pieces: Vec<Piece>,
    _filter_watch: Subscription,
}

impl Gallery {
    fn new(dark: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let filter = cx.new(|cx| InputState::new(window, cx).placeholder("Search: button, switch, card, old kit..."));
        let filter_watch = cx.subscribe(&filter, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        let shared = Shared::new(window, cx);
        let (dark_theme, light_theme) = theme_menu::saved_theme_names();
        Self { dark, dark_theme, light_theme, theme_menu_open: false, filter, shared, pieces: all_pieces(), _filter_watch: filter_watch }
    }

    fn header(&self, shown_count: usize, cx: &mut Context<Self>) -> Div {
        let muted = cx.theme().muted_foreground;
        let count = format!("{shown_count} of {}", self.pieces.len());
        let heading = ui::kit::accounts::two_tone("Gallery.", "Mirai's UI pieces, drawn the way Mirai draws them.", px(24.), cx);
        let search = div().w(px(340.)).child(Input::new(&self.filter).cleanable(true).prefix(ui::mirai_icon("search")));
        let count_label = ui::kit::accounts::mono(count, muted, cx);
        let theme_button = theme_menu::theme_button(self, cx);
        let mode_button = theme_menu::mode_button(self, cx);
        h_flex().w_full().gap_3().items_center().child(heading).child(div().flex_1()).child(search).child(count_label).child(theme_button).child(mode_button)
    }

    fn empty_message(&self, cx: &App) -> Div {
        let muted = cx.theme().muted_foreground;
        v_flex().w_full().py(px(80.)).items_center().child(ui::kit::accounts::mono("Nothing matches that search.", muted, cx))
    }
}

impl Render for Gallery {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let query = self.filter.read(cx).value().to_lowercase();
        let shown: Vec<&Piece> = self.pieces.iter().filter(|piece| piece_matches(piece, &query)).collect();
        let tiles: Vec<AnyElement> = shown
            .iter()
            .map(|piece| {
                let preview = (piece.draw)(&self.shared, window, cx);
                tile::tile(piece, preview, cx).into_any_element()
            })
            .collect();
        let body = if tiles.is_empty() { self.empty_message(cx) } else { tile::tile_grid(tiles) };
        let header = self.header(shown.len(), cx);
        let theme_list = theme_menu::theme_list(self, cx);
        let theme = cx.theme();
        v_flex()
            .id("gallery")
            .size_full()
            .overflow_y_scroll()
            .bg(theme.background)
            .text_color(theme.foreground)
            .font_family(theme.font_family.clone())
            .child(v_flex().w_full().p_8().gap_6().child(header).children(theme_list).child(body))
    }
}

fn main() {
    let dark = !std::env::args().any(|arg| arg == "light");
    gpui_kit::application().with_assets(ui::app_assets::MiraiAssets).run(move |cx| {
        ui::app_setup::init_look(dark, cx);
        let options = WindowOptions { window_bounds: Some(WindowBounds::centered(size(px(1720.), px(1000.)), cx)), ..Default::default() };
        gpui_kit::open_window(options, cx, move |window, cx| {
            window.set_window_title("Mirai gallery");
            cx.new(|cx| Gallery::new(dark, window, cx))
        })
        .expect("window opens");
    });
}
