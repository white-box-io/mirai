//! Synara settings primitives (`SettingsPanelPrimitives.tsx`, `settingsPanelStyles.ts`): a bordered card of rows
//! split by hairlines (`bg-foreground/2`, `rounded-xl`), a row with title, description and a control on the right,
//! a quiet section label above each card with small actions on its right, and the page header.
//! Rows and headers wrap: when the text block and the actions do not fit side by side, the actions drop under the text.

use super::tokens::*;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

/// `max-w-2xl`: the content column of most sections.
pub const SETTINGS_CONTENT_WIDTH: Pixels = px(672.);
/// `max-w-4xl`: wide sections (connectors, usage).
pub const SETTINGS_CONTENT_WIDTH_WIDE: Pixels = px(896.);
/// Tailwind `text-xl`.
const PAGE_TITLE_SIZE: Pixels = px(24.);
const SECTION_HEADER_SIZE: Pixels = px(11.);
/// Cards across Settings: small corners, like Accounts.
const CARD_RADIUS: Pixels = px(0.);
/// Row height of the page pattern.
const ROW_MIN_HEIGHT: Pixels = px(52.);
/// Header row of a list card.
const LIST_HEADER_HEIGHT: Pixels = px(36.);
/// The text block of a row never gets narrower than this; below it the actions wrap under the text.
const TEXT_BLOCK_MIN_WIDTH: Pixels = px(200.);
/// Leading tile of a list row (`size-8`).
const LEADING_TILE_SIZE: Pixels = px(32.);

/// Settings search: while a query is set, a row whose title and description miss it draws nothing. Matching
/// rows draw their own card edges, so a card whose rows all miss leaves nothing on screen.
pub mod search {
    use std::cell::{Cell, RefCell};

    thread_local! {
        static QUERY: RefCell<Option<String>> = const { RefCell::new(None) };
        static PAGE_MATCHES: Cell<usize> = const { Cell::new(0) };
    }

    /// Starts filtering by `query` (lowercased, trimmed), or stops when it is empty.
    pub fn begin(query: &str) {
        let query = query.trim().to_lowercase();
        QUERY.with(|cell| *cell.borrow_mut() = if query.is_empty() { None } else { Some(query) });
        PAGE_MATCHES.with(|cell| cell.set(0));
    }

    pub fn end() {
        begin("");
    }

    pub fn active() -> bool {
        QUERY.with(|cell| cell.borrow().is_some())
    }

    /// Rows that matched since the last call; resets the count (one call per page).
    pub fn take_page_matches() -> usize {
        PAGE_MATCHES.with(|cell| cell.replace(0))
    }

    /// True while the query is `@modified` (alone or with words after it).
    pub fn modified_only() -> bool {
        QUERY.with(|cell| cell.borrow().as_deref().is_some_and(is_modified_query))
    }

    pub(super) fn row_matches(title: &str, description: &str, key: &str, changed: bool) -> bool {
        let matched = QUERY.with(|cell| match cell.borrow().as_deref() {
            None => true,
            Some(query) => matches_row(query, title, description, key, changed),
        });
        if matched && active() {
            PAGE_MATCHES.with(|cell| cell.set(cell.get() + 1));
        }
        matched
    }

    fn is_modified_query(query: &str) -> bool {
        query.split_whitespace().next() == Some(MODIFIED_FILTER)
    }

    /// Typed alone or before other words, it shows only the settings that differ from their default.
    pub const MODIFIED_FILTER: &str = "@modified";

    /// Every word of the query must appear in the title, the description or the key.
    pub fn matches(query: &str, title: &str, description: &str) -> bool {
        matches_row(query, title, description, "", false) && !is_modified_query(query)
    }

    /// `@modified` keeps only changed settings; the other words must each appear in title, description or key.
    pub fn matches_row(query: &str, title: &str, description: &str, key: &str, changed: bool) -> bool {
        let query = query.trim().to_lowercase();
        let mut words = query.split_whitespace().peekable();
        if words.next_if_eq(&MODIFIED_FILTER).is_some() && !changed {
            return false;
        }
        let haystack = format!("{} {} {}", title.to_lowercase(), description.to_lowercase(), key.to_lowercase());
        words.all(|word| haystack.contains(word))
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn every_word_must_match() {
            assert!(super::matches("word wrap", "Word wrap", "Long lines wrap"));
            assert!(super::matches("save prettier", "Format on save", "Runs Prettier on Ctrl+S"));
            assert!(!super::matches("save minimap", "Format on save", "Runs Prettier"));
        }

        #[test]
        fn the_key_is_searched_too() {
            assert!(super::matches_row("editor.fontsize", "Font size", "Size of the code text.", "editor.fontSize", false));
            assert!(!super::matches_row("terminal.fontsize", "Font size", "Size of the code text.", "editor.fontSize", false));
        }

        #[test]
        fn modified_shows_only_changed_settings() {
            assert!(super::matches_row("@modified", "Word wrap", "", "editor.wordWrap", true));
            assert!(!super::matches_row("@modified", "Word wrap", "", "editor.wordWrap", false));
            assert!(super::matches_row("@modified wrap", "Word wrap", "", "editor.wordWrap", true));
            assert!(!super::matches_row("@modified minimap", "Word wrap", "", "editor.wordWrap", true));
            assert!(!super::matches("@modified", "Word wrap", ""));
        }

        #[test]
        fn a_plain_query_ignores_the_changed_flag() {
            assert!(super::matches_row("wrap", "Word wrap", "", "editor.wordWrap", false));
            assert!(super::matches_row("wrap", "Word wrap", "", "editor.wordWrap", true));
        }
    }
}

/// The card frame alone, for callers that lay out their own rows.
pub fn settings_card_frame(cx: &App) -> Div {
    let (surface, edge) = card_colors(cx);
    v_flex().w_full().overflow_hidden().bg(surface).border_1().border_color(edge).rounded(CARD_RADIUS)
}

/// The card's fill and edge colours.
fn card_colors(cx: &App) -> (Hsla, Hsla) {
    let theme = cx.theme();
    let dark = theme.mode.is_dark();
    let surface = if dark { theme.background.blend(theme.foreground.opacity(0.035)) } else { theme.background.blend(theme.foreground.opacity(0.025)) };
    let edge = if dark { theme.foreground.opacity(0.12) } else { theme.border };
    (surface, edge)
}

/// "Theme. Colours for dark and light.": the lead in grey, the sentence in ink, wrapping as one line of text.
pub fn two_tone_heading(lead: impl Into<SharedString>, rest: impl Into<SharedString>, size: Pixels, cx: &App) -> Div {
    let theme = cx.theme();
    let lead = with_full_stop(lead.into());
    let rest: SharedString = rest.into();
    let text = if rest.is_empty() { lead.to_string() } else { format!("{lead} {rest}") };
    let grey = HighlightStyle { color: Some(theme.muted_foreground), ..Default::default() };
    div()
        .text_size(size)
        .line_height(size * 1.18)
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.foreground)
        .child(StyledText::new(text).with_highlights(vec![(0..lead.len(), grey)]))
}

fn with_full_stop(lead: SharedString) -> String {
    let lead = lead.trim_end().to_string();
    if lead.ends_with(['.', '!', '?']) { lead } else { format!("{lead}.") }
}

/// Small text in the code font: hints, states, numbers.
pub fn mono_hint(text: impl Into<SharedString>, cx: &App) -> Div {
    let theme = cx.theme();
    div().font_family(theme.mono_font_family.clone()).text_size(text_ui_sm(cx)).text_color(foreground_secondary(cx)).child(text.into())
}

/// The rows of one section, a hairline under each. No frame: the modal's content area is the surface.
pub fn settings_card(rows: Vec<AnyElement>, cx: &App) -> Div {
    let divider = border(cx);
    if search::active() {
        // Each matching row draws its own line.
        return v_flex().w_full().children(rows);
    }
    v_flex().w_full().children(rows.into_iter().map(|row| div().w_full().border_b_1().border_color(divider).child(row)))
}

fn row_title(title: impl Into<SharedString>, cx: &App) -> Div {
    div().text_size(text_ui_lg(cx)).font_weight(FontWeight::MEDIUM).text_color(foreground(cx)).child(title.into())
}

fn row_description(description: SharedString, cx: &App) -> Div {
    div().text_size(text_ui_sm(cx)).text_color(cx.theme().muted_foreground).child(description)
}

/// Mono "changed" in the accent colour, shown next to the label of a setting that differs from its default.
fn changed_tag(cx: &App) -> Div {
    div().flex_none().font_family(cx.theme().mono_font_family.clone()).text_size(text_ui_xs(cx)).text_color(accent(cx)).child("changed")
}

/// What a row knows about its setting: the dotted key (searched), whether it differs from the default, and its reset button.
pub struct RowMeta {
    pub key: SharedString,
    pub changed: bool,
    pub reset: Option<AnyElement>,
}

impl RowMeta {
    pub fn none() -> Self {
        Self { key: SharedString::default(), changed: false, reset: None }
    }
}

/// One setting (`SettingsRow`): title and muted description left, the control right. Wraps on narrow panes.
pub fn settings_row(title: impl Into<SharedString>, description: impl Into<SharedString>, control: impl IntoElement, cx: &App) -> Div {
    settings_row_with(RowMeta::none(), title, description, control, cx)
}

/// Like `settings_row`, for a setting with a key: it can be found by key or `@modified`, and shows "changed" and a reset button.
pub fn settings_row_with(meta: RowMeta, title: impl Into<SharedString>, description: impl Into<SharedString>, control: impl IntoElement, cx: &App) -> Div {
    let description: SharedString = description.into();
    let title: SharedString = title.into();
    if !search::row_matches(&title, &description, &meta.key, meta.changed) {
        return div();
    }
    let divider = border(cx);
    let searching = search::active();
    let changed = meta.changed;
    h_flex()
        .when(searching, |row| row.border_b_1().border_color(divider))
        .w_full()
        .flex_wrap()
        .min_h(ROW_MIN_HEIGHT)
        .py(px(14.))
        .gap_x(space(2.5))
        .gap_y(space(2.))
        .items_center()
        .child(
            v_flex()
                .flex_1()
                .min_w(TEXT_BLOCK_MIN_WIDTH)
                .gap(space(0.5))
                .child(h_flex().gap(space(2.)).items_center().child(row_title(title, cx)).when(changed, |line| line.child(changed_tag(cx))))
                .when(!description.is_empty(), |column| column.child(row_description(description, cx))),
        )
        .child(div().flex_none().max_w_full().flex().items_center().gap(space(2.)).children(meta.reset).child(control))
}

/// How a line of quiet state text is coloured.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LineTone {
    Muted,
    Warning,
    Danger,
}

/// A short line of state text ("Ready", "Not tested", "At limit · resets in 2h"). No dot, no pill.
pub fn status_text(label: impl Into<SharedString>, tone: LineTone, cx: &App) -> Div {
    let theme = cx.theme();
    let color = match tone {
        LineTone::Muted => foreground_secondary(cx),
        LineTone::Warning => theme.warning,
        LineTone::Danger => theme.danger,
    };
    div().min_w_0().truncate().text_size(text_ui(cx)).text_color(color).child(label.into())
}

/// A truncated description line of a list row.
pub fn settings_line(text: impl Into<SharedString>, tone: LineTone, cx: &App) -> Div {
    status_text(text, tone, cx)
}

/// Neutral leading tile of a list row: a muted icon on a faint square.
pub fn settings_leading_tile(icon_name: &'static str, cx: &App) -> Div {
    div()
        .size(LEADING_TILE_SIZE)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(radius_md())
        .bg(foreground(cx).opacity(0.04))
        .border_1()
        .border_color(border(cx))
        .child(crate::mirai_icon(icon_name).size(ICON_16).text_color(foreground_secondary(cx)))
}

/// A row of a list inside a card (`SettingsListRow`): leading tile, title with muted lines under it, actions right.
/// The text block truncates and the actions never shrink; on a narrow pane the actions wrap under the text.
pub fn settings_list_row(leading: Option<AnyElement>, title: impl Into<SharedString>, lines: Vec<Div>, actions: impl IntoElement, cx: &App) -> Div {
    let mut text_block = v_flex().flex_1().min_w_0().gap(space(0.5)).child(row_title(title, cx).truncate());
    for line in lines {
        text_block = text_block.child(line);
    }
    h_flex()
        .w_full()
        .flex_wrap()
        .min_h(ROW_MIN_HEIGHT)
        .px(space(3.))
        .py(space(2.))
        .gap_x(space(2.5))
        .gap_y(space(2.))
        .items_center()
        .child(h_flex().flex_1().min_w(TEXT_BLOCK_MIN_WIDTH).gap(space(3.)).items_center().children(leading).child(text_block))
        .child(div().flex_none().max_w_full().flex().items_center().gap(space(2.)).child(actions))
}

/// Dashed block for "nothing here yet" (`SettingsEmptyState`): a centred title and one muted line.
pub fn settings_empty_state(title: impl Into<SharedString>, hint: impl Into<SharedString>, cx: &App) -> Div {
    let hint: SharedString = hint.into();
    v_flex()
        .w_full()
        .px(space(4.))
        .py(space(8.))
        .gap(space(1.))
        .items_center()
        .text_center()
        .border_1()
        .border_dashed()
        .border_color(border(cx))
        .rounded(CARD_RADIUS)
        .child(div().text_size(text_ui(cx)).font_weight(FontWeight::MEDIUM).text_color(foreground(cx)).child(title.into()))
        .when(!hint.is_empty(), |block| block.child(div().text_size(text_ui(cx)).text_color(foreground_secondary(cx)).child(hint)))
}

/// Quiet label above a card (`px-2 py-1 text-ui text-muted-foreground`).
pub fn settings_section_label(label: impl Into<SharedString>, cx: &App) -> Div {
    div().px(space(2.)).py(space(1.)).text_size(text_ui(cx)).text_color(foreground_secondary(cx)).child(label.into())
}

/// `SettingsSectionShell`: the label outside the card, small actions on its right, then the content.
/// On a narrow pane the actions wrap under the label.
pub fn settings_section_shell(title: impl Into<SharedString>, description: impl Into<SharedString>, action: Option<AnyElement>, content: impl IntoElement, cx: &App) -> Div {
    if search::active() {
        let _ = (title, description, action);
        return div().w_full().child(content);
    }
    let _ = description;
    let heading = div().flex_1().min_w(TEXT_BLOCK_MIN_WIDTH).child(section_header(title, cx));
    v_flex().w_full().gap(px(6.)).child(h_flex().w_full().flex_wrap().items_center().gap_x(space(2.)).gap_y(space(1.)).child(heading).children(action.map(|action| div().flex_none().child(action)))).child(content)
}

/// Mono uppercase 11 px muted label above a group of rows.
fn section_header(title: impl Into<SharedString>, cx: &App) -> Div {
    let title: SharedString = title.into();
    div()
        .pt(space(2.))
        .font_family(cx.theme().mono_font_family.clone())
        .text_size(SECTION_HEADER_SIZE)
        .text_color(cx.theme().muted_foreground)
        .child(title.to_uppercase())
}

/// A labelled group: label, one-line muted description, then the card.
pub fn settings_section(title: impl Into<SharedString>, description: impl Into<SharedString>, card: impl IntoElement, cx: &App) -> Div {
    settings_section_shell(title, description, None, card, cx)
}

/// Like `settings_section`, with a small action (Add, Refresh) on the right of the label.
pub fn settings_section_with_action(title: impl Into<SharedString>, description: impl Into<SharedString>, action: impl IntoElement, card: impl IntoElement, cx: &App) -> Div {
    settings_section_shell(title, description, Some(action.into_any_element()), card, cx)
}

/// The 36 px header row of a list card: small uppercase muted column names. Put it first in `settings_card` rows.
pub fn list_header(columns: &[&str], cx: &App) -> AnyElement {
    let mut header = h_flex().w_full().h(LIST_HEADER_HEIGHT).px(space(3.)).gap(space(2.5)).items_center();
    for (position, name) in columns.iter().enumerate() {
        let cell = div().text_size(crate::kit::scale::TypeStyle::Caption.size(cx)).font_weight(FontWeight::MEDIUM).text_color(foreground_secondary(cx)).child(name.to_uppercase());
        header = header.child(if position == 0 { cell.flex_1().min_w_0() } else { cell.flex_none() });
    }
    header.into_any_element()
}

/// "Global default" (grey) or "This project" (accent tint).
pub fn source_chip(is_project: bool, cx: &App) -> Div {
    let theme = cx.theme();
    let (label, text_color, fill) = if is_project { ("This project", theme.foreground, theme.primary.opacity(0.18)) } else { ("Global default", theme.muted_foreground, theme.muted_foreground.opacity(0.12)) };
    div().flex_none().px(space(1.5)).h(px(20.)).flex().items_center().rounded(radius_sm()).bg(fill).text_size(text_ui_sm(cx)).text_color(text_color).child(label)
}

/// Project chips for a "Used by" column, or a muted "Not used".
pub fn used_by_chips(names: &[String], cx: &App) -> Div {
    let theme = cx.theme();
    if names.is_empty() {
        return div().text_size(text_ui_sm(cx)).text_color(theme.muted_foreground).child("Not used");
    }
    let mut chips = h_flex().flex_wrap().gap(space(1.));
    for name in names {
        chips = chips.child(div().px(space(1.5)).h(px(20.)).flex().items_center().rounded(radius_sm()).border_1().border_color(border(cx)).text_size(text_ui_sm(cx)).text_color(foreground(cx)).child(name.clone()));
    }
    chips
}

/// Page title (`text-xl`) and one-line description on the first row; the page's own actions on a
/// second row, left-aligned under the title.
pub fn settings_page_header(title: impl Into<SharedString>, description: impl Into<SharedString>, action: impl IntoElement, cx: &App) -> Div {
    let _ = description;
    let title: SharedString = title.into();
    let title_line = div().text_size(PAGE_TITLE_SIZE).line_height(PAGE_TITLE_SIZE * 1.18).font_weight(FontWeight::MEDIUM).text_color(foreground(cx)).child(title);
    if search::active() {
        let _ = action;
        return v_flex().w_full().child(title_line);
    }
    h_flex().w_full().flex_wrap().items_center().gap_x(space(3.)).gap_y(space(2.)).child(div().flex_1().min_w(TEXT_BLOCK_MIN_WIDTH).child(title_line)).child(div().min_w_0().max_w_full().child(action))
}
