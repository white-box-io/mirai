//! Mirai's own page pieces: two-tone headings, figure and item cards, drawer tiles, settings rows.

use super::{row, stack};
use crate::catalog::{Piece, Shared};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit::*;
use ui::kit::accounts::{card, card_grid, figure_card, mono, two_tone};
use ui::kit::item_card::{CardFacts, StateTone, item_card};
use ui::kit::settings::{mono_hint, settings_card, settings_row, settings_section, two_tone_heading};
use ui::kit::tiles::drawer_tile;

const GROUP: &str = "Mirai kit";

pub fn pieces() -> Vec<Piece> {
    vec![
        Piece::new("Two-tone heading", GROUP, "Page title 24 px, section title 19 px.", headings).wide().search_words("title heading text"),
        Piece::new("Figure cards", GROUP, "Big number, label, optional bar, mono hint.", figure_cards).wide().search_words("stats number meter quota"),
        Piece::new("Item cards", GROUP, "Servers, databases, MCP: two per row.", item_cards).wide().search_words("card grid server account"),
        Piece::new("Plain card", GROUP, "card(): border, small radius, soft surface.", plain_card).search_words("surface box"),
        Piece::new("Drawer tiles", GROUP, "Add-account provider tiles: chosen, plain.", drawer_tiles).search_words("provider tile drawer"),
        Piece::new("Mono labels", GROUP, "Small code-font text for emails, states, numbers.", mono_labels).search_words("mono hint label"),
        Piece::new("Settings section", GROUP, "Title, description, card of rows.", settings_demo).wide().search_words("settings row switch"),
    ]
}

fn headings(_: &Shared, _: &mut Window, cx: &mut App) -> AnyElement {
    v_flex()
        .w_full()
        .gap_4()
        .child(two_tone_heading("Accounts.", "The AI logins Mirai runs your work on.", px(24.), cx))
        .child(two_tone("Providers.", "Each one signs in its own way.", px(19.), cx))
        .into_any_element()
}

fn figure_cards(_: &Shared, _: &mut Window, cx: &mut App) -> AnyElement {
    let ink = cx.theme().foreground;
    let warning = cx.theme().warning;
    h_flex()
        .w_full()
        .gap_3()
        .items_stretch()
        .child(figure_card("6".to_string(), "accounts", Some((0.4, ink)), "2 limited".to_string(), cx))
        .child(figure_card("88%".to_string(), "weekly quota", Some((0.88, warning)), "resets Monday".to_string(), cx))
        .child(figure_card("2".to_string(), "projects linked", None, "use an account".to_string(), cx))
        .into_any_element()
}

fn sample_facts(name: &str, sub: &str, state: &'static str, state_tone: StateTone) -> CardFacts {
    let lines = vec![("protocol", "SSH".to_string()), ("login with", "password".to_string())];
    CardFacts { name: name.to_string(), sub: sub.to_string(), state, state_tone, lines, note: "used by 2 projects".to_string() }
}

fn card_actions(id: &'static str) -> Div {
    let edit = Button::new(SharedString::from(format!("{id}-edit"))).small().outline().label("Edit");
    let remove = Button::new(SharedString::from(format!("{id}-remove"))).small().ghost().icon(ui::mirai_icon("trash"));
    h_flex().gap_1().items_center().child(edit).child(remove)
}

fn item_cards(_: &Shared, _: &mut Window, cx: &mut App) -> AnyElement {
    let first = item_card(sample_facts("Office server", "root@10.0.0.4", "connected", StateTone::Quiet), card_actions("card-one"), cx);
    let second = item_card(sample_facts("Staging", "deploy@staging", "failed", StateTone::Failed), card_actions("card-two"), cx);
    div().w_full().child(card_grid(vec![first, second])).into_any_element()
}

fn plain_card(_: &Shared, _: &mut Window, cx: &mut App) -> AnyElement {
    let muted = cx.theme().muted_foreground;
    card(cx)
        .w_full()
        .p(px(18.))
        .gap(px(6.))
        .child(div().text_size(px(28.)).font_weight(FontWeight::MEDIUM).child("12"))
        .child(div().text_sm().child("plain card()"))
        .child(mono("mono label", muted, cx))
        .into_any_element()
}

fn provider_tile(id: &'static str, provider: &'static str, name: &'static str, command: &'static str, chosen: bool, cx: &App) -> AnyElement {
    let muted = cx.theme().muted_foreground;
    drawer_tile(id, chosen, cx)
        .child(ui::brand_icon(provider, px(22.), cx.theme()))
        .child(v_flex().gap_1().child(div().text_sm().font_weight(FontWeight::MEDIUM).child(name)).child(mono(command, muted, cx)))
        .into_any_element()
}

fn drawer_tiles(_: &Shared, _: &mut Window, cx: &mut App) -> AnyElement {
    let border = cx.theme().border;
    h_flex()
        .w_full()
        .items_stretch()
        .border_1()
        .border_color(border)
        .child(div().flex_1().border_r_1().border_color(border).child(provider_tile("tile-codex", "codex", "Codex", "codex login", true, cx)))
        .child(div().flex_1().child(provider_tile("tile-kiro", "kiro", "Kiro", "kiro-cli login", false, cx)))
        .into_any_element()
}

fn mono_labels(_: &Shared, _: &mut Window, cx: &mut App) -> AnyElement {
    let theme = cx.theme();
    let (ink, muted, good) = (theme.foreground, theme.muted_foreground, theme.success);
    stack()
        .child(row().gap_4().child(mono("name@mail.com", ink, cx)).child(mono("connected", good, cx)).child(mono("12 / 40", muted, cx)))
        .child(mono_hint("mono_hint: a small grey hint", cx))
        .into_any_element()
}

fn settings_demo(_: &Shared, _: &mut Window, cx: &mut App) -> AnyElement {
    let rows = vec![
        settings_row("Sounds", "Soft clicks for buttons and panels.", Switch::new("settings-sounds").checked(true), cx).into_any_element(),
        settings_row("Notifications", "Desktop alert when a worker finishes.", Switch::new("settings-notify"), cx).into_any_element(),
    ];
    let card = settings_card(rows, cx);
    div().w_full().child(settings_section("Look", "How Mirai looks and sounds on this PC.", card, cx)).into_any_element()
}
