//! Display pieces: markdown text, spinner, loaders, slider, select, key caps, scroll area, split panels, brand icons.

use super::{row, stack};
use crate::catalog::{Piece, Shared};
use agent::store::WorkingAnimation;
use gpui_kit::component::kbd::Kbd;
use gpui_kit::component::resizable::{h_resizable, resizable_panel};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::select::Select;
use gpui_kit::component::slider::Slider;
use gpui_kit::component::text::TextView;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, v_flex};
use gpui_kit::*;

const GROUP: &str = "Display";

const SAMPLE_MARKDOWN: &str = "## Plan\nPull the **office** tables, then compare.\n\n- `orders` and `payments`\n- check the *status* flags\n\n```sql\nSELECT id FROM orders LIMIT 5;\n```";

pub fn pieces() -> Vec<Piece> {
    vec![
        Piece::new("Markdown text", GROUP, "TextView::markdown, as agent replies render.", markdown).wide().search_words("text reply heading code"),
        Piece::new("Spinner and loaders", GROUP, "ui::spinner, Drive and Bloom working loaders.", loaders).search_words("loading working animation"),
        Piece::new("Slider", GROUP, "Slider with SliderState, as in Context settings.", slider).search_words("range"),
        Piece::new("Select", GROUP, "Searchable Select, as the database picker.", select).search_words("dropdown picker combo"),
        Piece::new("Key caps", GROUP, "Kbd from a keystroke, as in the file finder.", keys).search_words("kbd shortcut keyboard"),
        Piece::new("Scroll area", GROUP, "overflow_y_scrollbar on a list.", scroll_area).search_words("scrollbar list"),
        Piece::new("Split panels", GROUP, "h_resizable: drag the line between panels.", split_panels).wide().search_words("resizable panel drag"),
        Piece::new("Brand icons", GROUP, "ui::brand_icon for each provider.", brand_icons).search_words("logo provider codex kiro"),
    ]
}

fn markdown(_: &Shared, _: &mut Window, cx: &mut App) -> AnyElement {
    div().w_full().child(TextView::markdown("gallery-markdown", SAMPLE_MARKDOWN).selectable(true).text_size(ui::synara::ui_size(cx))).into_any_element()
}

fn loaders(_: &Shared, _: &mut Window, cx: &mut App) -> AnyElement {
    let ink = cx.theme().foreground;
    row()
        .gap_4()
        .child(ui::spinner(ink))
        .child(ui::working_animation::working_loader(WorkingAnimation::Drive, ink))
        .child(ui::working_animation::working_loader(WorkingAnimation::Bloom, ink))
        .into_any_element()
}

fn slider(shared: &Shared, _: &mut Window, _: &mut App) -> AnyElement {
    div().w(px(240.)).child(Slider::new(&shared.slider)).into_any_element()
}

fn select(shared: &Shared, _: &mut Window, _: &mut App) -> AnyElement {
    div().w(px(260.)).child(Select::new(&shared.select).small().placeholder("Pick a database").search_placeholder("Search databases")).into_any_element()
}

fn keys(_: &Shared, _: &mut Window, _: &mut App) -> AnyElement {
    let keystrokes = ["ctrl-p", "ctrl-shift-p", "alt-enter", "escape"];
    row().gap_3().children(keystrokes.into_iter().filter_map(|text| Keystroke::parse(text).ok()).map(Kbd::new)).into_any_element()
}

fn scroll_area(_: &Shared, _: &mut Window, cx: &mut App) -> AnyElement {
    let border = cx.theme().border;
    let lines = (1..=30).map(|number| div().px_3().py_1().text_sm().child(format!("Row {number}")));
    div().w(px(260.)).h(px(140.)).border_1().border_color(border).child(v_flex().id("gallery-scroll").size_full().overflow_y_scrollbar().children(lines)).into_any_element()
}

fn panel_label(text: &'static str, cx: &App) -> Div {
    div().size_full().flex().items_center().justify_center().text_sm().text_color(cx.theme().muted_foreground).child(text)
}

fn split_panels(_: &Shared, _: &mut Window, cx: &mut App) -> AnyElement {
    let border = cx.theme().border;
    let split = h_resizable("gallery-split").child(resizable_panel().child(panel_label("Sidebar", cx))).child(resizable_panel().child(panel_label("Editor", cx)));
    div().w_full().h(px(140.)).border_1().border_color(border).child(split).into_any_element()
}

fn brand_icons(_: &Shared, _: &mut Window, cx: &mut App) -> AnyElement {
    let providers = ["claude", "codex", "kiro", "opencode", "qoder", "agy", "kaggle"];
    let theme = cx.theme();
    stack().child(row().gap_4().children(providers.into_iter().map(|provider| ui::brand_icon(provider, px(24.), theme)))).into_any_element()
}
