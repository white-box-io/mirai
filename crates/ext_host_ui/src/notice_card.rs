//! How an extension notice looks (Lumi "Extension notice", approved Dec 31): a 380 px floating card. A quiet top
//! row says who it is from (the extension's own icon and short name), how long ago, and has the close button; under
//! it the message (14 px medium, a red or amber mark for errors and warnings), its detail, and the extension's
//! buttons, the first one blue. A sign-in waiting for the browser shows a thin moving line along the bottom edge.

use std::path::PathBuf;
use std::time::Duration;

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::h_flex;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ui::kit::tokens;

use crate::ExtHost;
use crate::messages::Notice;

const CARD_WIDTH: Pixels = px(380.);
const BUTTON_HEIGHT: Pixels = px(28.);
/// At most this many notices show at once; the newest are kept.
const MAX_SHOWN: usize = 4;

/// Who a notice is from: the extension's short name and its icon file, when it ships one.
#[derive(Debug, Clone, Default)]
pub struct NoticeSource {
    pub name: String,
    pub icon: Option<PathBuf>,
}

impl ExtHost {
    /// The source of a notice from `extension_id` (any case); `label` is the name the host sent with it.
    pub(crate) fn notice_source(&self, extension_id: &str, label: Option<&str>) -> Option<NoticeSource> {
        let extension = self.extensions.iter().find(|extension| !extension_id.is_empty() && extension.id.eq_ignore_ascii_case(extension_id));
        let readable = |name: &&str| !name.is_empty() && !name.starts_with('%');
        let full = label
            .filter(readable)
            .or_else(|| extension.and_then(|extension| extension.description["displayName"].as_str()).filter(readable))
            .or_else(|| extension.and_then(|extension| extension.description["name"].as_str()).filter(readable))?;
        let icon = extension
            .and_then(|extension| Some(extension.location.join(extension.description["icon"].as_str()?)))
            .filter(|path| path.is_file());
        Some(NoticeSource { name: short_name(full), icon })
    }

    /// This host's open notices as cards for `notice_stack`, newest first.
    pub fn notice_cards(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut cards = Vec::new();
        for notice in self.notices.list.iter().rev().take(MAX_SHOWN) {
            cards.push(self.notice_card(notice, cx));
        }
        cards
    }

    fn notice_card(&self, notice: &Notice, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let id = notice.id;
        let muted = theme.muted_foreground;
        let foreground = theme.foreground;
        let small = tokens::text_ui_sm(cx);
        let row_hover = tokens::row_hover(cx);
        let secondary_fill = tokens::secondary_fill(cx);
        let secondary_hover = tokens::secondary_fill_hover(cx);

        let mark = match notice.source.as_ref().and_then(|source| source.icon.clone()) {
            Some(path) => img(path).size(tokens::ICON).rounded(tokens::radius_xs()).flex_none().into_any_element(),
            None => ui::mirai_icon("extensions").text_color(muted).flex_none().into_any_element(),
        };
        let from = notice.source.as_ref().map_or("Extension".to_owned(), |source| source.name.clone());
        let close = div()
            .id(SharedString::from(format!("ext-notice-close-{id}")))
            .flex_none()
            .size(px(24.))
            .mr(px(-4.))
            .rounded(tokens::radius_sm())
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .text_color(muted)
            .hover(move |close| close.bg(row_hover).text_color(foreground))
            .child(ui::mirai_icon("close"))
            .on_click(cx.listener(move |this, _, _, cx| this.dismiss_notice(id, None, cx)));
        let head = h_flex()
            .h(px(20.))
            .gap(px(8.))
            .items_center()
            .child(mark)
            .child(div().min_w_0().truncate().text_size(small).text_color(muted).child(from))
            .child(div().flex_1())
            .child(div().flex_none().font_family(theme.mono_font_family.clone()).text_size(small).text_color(muted).child(age_label(notice.shown.elapsed())))
            .child(close);

        let tone = match notice.severity {
            3 => Some(("error", theme.danger)),
            2 => Some(("warning", theme.warning)),
            _ => None,
        };
        let title = h_flex()
            .items_start()
            .gap(px(8.))
            .when_some(tone, |title, (icon, color)| title.child(div().h(px(20.)).flex().items_center().flex_none().child(ui::mirai_icon(icon).text_color(color))))
            .child(div().flex_1().min_w_0().text_size(tokens::text_ui_lg(cx)).line_height(px(20.)).font_weight(FontWeight::MEDIUM).text_color(theme.foreground).child(notice.text.clone()));

        let buttons: Vec<Button> = notice
            .buttons
            .iter()
            .enumerate()
            .map(|(index, (label, handle))| {
                let handle = handle.clone();
                let button_id = SharedString::from(format!("ext-notice-{id}-{index}"));
                // The extension's first button is the main one, unless it only cancels (a sign-in in progress).
                let main = index == 0 && label != "Cancel";
                let button = if main {
                    ui::kit::composer::accent_button(button_id, label.clone(), cx)
                } else {
                    Button::new(button_id)
                        .ghost()
                        .bg(secondary_fill)
                        .hover(move |button| button.bg(secondary_hover))
                        .text_color(foreground)
                        .font_weight(FontWeight::MEDIUM)
                        .label(label.clone())
                };
                button
                    .h(BUTTON_HEIGHT)
                    .px(px(10.))
                    .rounded(tokens::radius_md())
                    .text_size(small)
                    .on_click(cx.listener(move |this, _, _, cx| this.dismiss_notice(id, Some(handle.clone()), cx)))
            })
            .collect();

        let card = ui::kit::menu::popover_surface(cx)
            .relative()
            .w(CARD_WIDTH)
            .p(px(12.))
            .gap(px(6.))
            .child(head)
            .child(title)
            .when(!notice.detail.is_empty(), |card| {
                card.child(div().text_size(tokens::text_ui(cx)).line_height(px(20.)).text_color(tokens::foreground_secondary(cx)).child(notice.detail.clone()))
            })
            .when(!buttons.is_empty(), |card| card.child(h_flex().mt(px(6.)).gap(px(6.)).items_center().children(buttons)))
            .when(notice.progress.is_some(), |card| card.child(progress_line(id, tokens::accent(cx))));
        ui::motion::enter(card, ElementId::Name(format!("ext-notice-in-{id}").into()), ui::motion::POP_ENTER, ui::motion::Easing::EaseOutCubic, ui::motion::Start::Below(4.))
    }
}

/// A 2 px track along the card's bottom edge with a segment sliding across it while the work runs.
fn progress_line(id: u64, accent: Hsla) -> AnyElement {
    let segment = div().absolute().top_0().bottom_0().w(relative(0.3)).bg(accent);
    let moving = ui::animation_gate::animate_while_active(segment, ElementId::Name(format!("ext-notice-line-{id}").into()), 1200, |segment, progress| {
        segment.left(relative(progress * 1.3 - 0.3))
    });
    div().absolute().left_0().right_0().bottom_0().h(px(2.)).overflow_hidden().bg(accent.opacity(0.15)).child(moving).into_any_element()
}

/// The name people know an extension by: `Windsurf Plugin (formerly Codeium): AI Coding…` reads as
/// `Windsurf Plugin`. Cut at the first `:`, `(` or ` - `, at most 32 characters.
pub(crate) fn short_name(full: &str) -> String {
    let cut = full.find([':', '(']).map_or(full, |at| &full[..at]);
    let cut = cut.split(" - ").next().unwrap_or(cut).trim();
    let name = if cut.is_empty() { full.trim() } else { cut };
    if name.chars().count() <= 32 {
        return name.to_owned();
    }
    let mut short: String = name.chars().take(31).collect();
    short.push('…');
    short
}

/// `now`, `4m`, `2h`.
fn age_label(age: Duration) -> String {
    let minutes = age.as_secs() / 60;
    match minutes {
        0 => "now".to_owned(),
        1..=59 => format!("{minutes}m"),
        _ => format!("{}h", minutes / 60),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_extension_names_are_cut_to_what_people_call_them() {
        assert_eq!(short_name("Windsurf Plugin (formerly Codeium): AI Coding Autocomplete and Chat"), "Windsurf Plugin");
        assert_eq!(short_name("GitLens — Git supercharged"), "GitLens — Git supercharged");
        assert_eq!(short_name("Prettier - Code formatter"), "Prettier");
        assert_eq!(short_name(": odd"), ": odd");
        assert_eq!(short_name(&"x".repeat(40)).chars().count(), 32);
    }

    #[test]
    fn ages_read_short() {
        assert_eq!(age_label(Duration::from_secs(20)), "now");
        assert_eq!(age_label(Duration::from_secs(150)), "2m");
        assert_eq!(age_label(Duration::from_secs(7300)), "2h");
    }
}
