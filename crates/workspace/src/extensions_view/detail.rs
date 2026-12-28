//! The extension editor on the right, as VS Code draws it: a header with the big icon, the name, the publisher,
//! downloads and rating, the description and the buttons; then the DETAILS / FEATURES / CHANGELOG tabs over the
//! README (with the facts column beside it), the contributions, or the changelog.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::text::TextView;
use gpui_kit::component::{Disableable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::row::{format_count, letter_icon};
use super::{DetailTab, ExtensionsView};
use crate::drawer::{card, list_row, loading_note, meta_text, state_note};
use crate::settings_kit::CONTROL_HEIGHT;

const HEADER_ICON: Pixels = px(128.);

/// What the header shows, from the installed copy and the marketplace, whichever is known.
pub(super) struct Header {
    pub id: String,
    pub name: String,
    pub publisher: String,
    pub verified: bool,
    pub description: String,
    pub version: String,
    pub downloads: Option<u64>,
    pub rating: Option<f64>,
    pub reviews: u64,
    pub icon_url: Option<String>,
}

impl ExtensionsView {
    pub(super) fn header_facts(&self) -> Option<Header> {
        let detail = self.selected.as_ref()?;
        let market = detail.market.as_ref().and_then(|market| market.as_ref().ok());
        let local = self.installed(&detail.id);
        let pick = |local: Option<String>, market: Option<String>| local.filter(|text| !text.is_empty()).or(market).unwrap_or_default();
        Some(Header {
            id: local.map(|extension| extension.id.clone()).or_else(|| market.map(|details| details.id.clone())).unwrap_or_else(|| detail.id.clone()),
            name: pick(local.map(|extension| extension.display_name.clone()), market.map(|details| details.display_name.clone())),
            publisher: pick(market.map(|details| details.publisher.clone()), local.map(|extension| extension.publisher.clone())),
            verified: market.is_some_and(|details| details.verified),
            description: pick(local.map(|extension| extension.description.clone()), market.map(|details| details.description.clone())),
            version: pick(local.map(|extension| extension.version.clone()), market.map(|details| details.version.clone())),
            downloads: market.map(|details| details.downloads),
            rating: market.and_then(|details| details.rating),
            reviews: market.map(|details| details.reviews).unwrap_or(0),
            icon_url: market.and_then(|details| details.icon_url.clone()),
        })
    }

    pub(super) fn render_detail(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let Some(header) = self.header_facts() else {
            return state_note("extensions", "Select an extension to see its details, features and changelog.", None, cx).h_full().justify_center().into_any_element();
        };
        let tab = self.selected.as_ref().map(|detail| detail.tab).unwrap_or_default();
        let body = match tab {
            DetailTab::Details => h_flex().size_full().items_start().child(self.render_markdown_pane("ext-readme", true, cx)).child(self.render_detail_side(cx)).into_any_element(),
            DetailTab::Features => self.render_features(cx),
            DetailTab::Changelog => self.render_markdown_pane("ext-changelog", false, cx),
        };
        v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .bg(::theme::palette(cx).panel)
            .child(self.render_detail_header(&header, cx))
            .child(self.render_detail_tabs(tab, cx))
            .child(div().flex_1().min_h_0().child(body))
            .into_any_element()
    }

    fn render_detail_header(&mut self, header: &Header, cx: &mut Context<Self>) -> AnyElement {
        let palette = ::theme::palette(cx);
        let icon = match self.icon_for(&header.id, header.icon_url.as_deref(), cx) {
            Some(path) => img(path).size(HEADER_ICON).flex_none().into_any_element(),
            None => letter_icon(&header.name, HEADER_ICON, cx),
        };
        let facts = h_flex()
            .gap_3()
            .items_center()
            .text_size(ui::kit::tokens::text_ui(cx))
            .text_color(palette.text_muted)
            .child(h_flex().gap_1().items_center().child(div().text_color(palette.text).child(header.publisher.clone())).when(header.verified, |line| line.child(div().text_color(palette.text_soft).child("✓"))))
            .when_some(header.downloads, |line, downloads| line.child(div().child("|")).child(format!("⤓ {}", format_count(downloads))))
            .when_some(header.rating.filter(|rating| *rating > 0.), |line, rating| line.child(div().child("|")).child(format!("{} ({})", stars(rating), header.reviews)));
        h_flex()
            .flex_none()
            .px_5()
            .pt_5()
            .pb_4()
            .gap_5()
            .items_start()
            .child(icon)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_2()
                    .child(
                        h_flex()
                            .gap_2()
                            .items_baseline()
                            .child(div().text_2xl().font_weight(FontWeight::MEDIUM).text_color(palette.text).child(header.name.clone()))
                            .when(!header.version.is_empty(), |line| line.child(meta_text(format!("v{}", header.version), cx))),
                    )
                    .child(facts)
                    .child(div().text_size(ui::kit::tokens::text_ui(cx)).text_color(palette.text_soft).child(header.description.clone()))
                    .child(self.render_detail_buttons(&header.id, cx)),
            )
            .into_any_element()
    }

    fn render_detail_buttons(&mut self, id: &str, cx: &mut Context<Self>) -> AnyElement {
        let buttons = h_flex().gap_2().pt_1().items_center();
        if self.is_busy(id) {
            let label = if self.is_vscode_installed(id) { "Working…" } else { "Installing…" };
            return buttons.child(Button::new("ext-detail-busy").primary().h(CONTROL_HEIGHT).label(label).disabled(true)).into_any_element();
        }
        let id = id.to_owned();
        let Some(installed_id) = self.installed(&id).map(|extension| extension.id.clone()) else {
            return buttons
                .child(Button::new("ext-detail-install").primary().h(CONTROL_HEIGHT).label("Install").on_click(cx.listener(move |this, _, _, cx| this.install_vscode(id.clone(), cx))))
                .into_any_element();
        };
        let disabled = self.is_disabled(&installed_id);
        let update = self.updates.get(&installed_id.to_lowercase()).cloned();
        let (update_id, toggle_id, remove_id) = (installed_id.clone(), installed_id.clone(), installed_id);
        buttons
            .when_some(update, |buttons, version| {
                buttons.child(Button::new("ext-detail-update").primary().h(CONTROL_HEIGHT).label(format!("Update to v{version}")).on_click(cx.listener(move |this, _, _, cx| this.install_vscode(update_id.clone(), cx))))
            })
            .child(Button::new("ext-detail-toggle").outline().h(CONTROL_HEIGHT).label(if disabled { "Enable" } else { "Disable" }).on_click(cx.listener(move |this, _, _, cx| this.set_vscode_disabled(toggle_id.clone(), !disabled, cx))))
            .child(Button::new("ext-detail-uninstall").danger().h(CONTROL_HEIGHT).label("Uninstall").on_click(cx.listener(move |this, _, _, cx| this.uninstall_vscode(remove_id.clone(), cx))))
            .when(disabled, |buttons| buttons.child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(::theme::palette(cx).text_muted).child("This extension is disabled.")))
            .into_any_element()
    }

    fn render_detail_tabs(&self, current: DetailTab, cx: &mut Context<Self>) -> AnyElement {
        let line = ::theme::palette(cx).line;
        let tab = |id: &'static str, label: &'static str, tab: DetailTab, cx: &mut Context<Self>| {
            list_row(id, tab == current, cx).w_auto().child(label).on_click(cx.listener(move |this, _, _, cx| this.set_detail_tab(tab, cx)))
        };
        h_flex()
            .flex_none()
            .px_5()
            .pb_2()
            .gap(px(2.))
            .border_b_1()
            .border_color(line)
            .child(tab("ext-tab-details", "Details", DetailTab::Details, cx))
            .child(tab("ext-tab-features", "Features", DetailTab::Features, cx))
            .child(tab("ext-tab-changelog", "Changelog", DetailTab::Changelog, cx))
            .into_any_element()
    }

    fn render_markdown_pane(&self, id: &'static str, readme: bool, cx: &mut Context<Self>) -> AnyElement {
        let detail = self.selected.as_ref();
        let text = if readme { detail.and_then(|detail| detail.readme.clone()) } else { detail.and_then(|detail| detail.changelog.clone()) };
        let content = match text {
            None => loading_note("Loading…", cx).into_any_element(),
            Some(text) if text.trim().is_empty() => state_note("extensions", if readme { "This extension has no README." } else { "This extension has no changelog." }, None, cx).into_any_element(),
            Some(text) => {
                let key = format!("{id}-{}", detail.map(|detail| detail.id.as_str()).unwrap_or_default());
                TextView::markdown(SharedString::from(key), text).selectable(true).into_any_element()
            }
        };
        div().id(id).flex_1().min_w_0().h_full().overflow_y_scrollbar().child(div().px_5().py_4().max_w(px(860.)).child(content)).into_any_element()
    }

    fn render_features(&self, cx: &mut Context<Self>) -> AnyElement {
        let palette = ::theme::palette(cx);
        let groups = self.selected.as_ref().and_then(|detail| detail.features.clone());
        let content: Vec<AnyElement> = match groups {
            None => vec![loading_note("Loading…", cx).into_any_element()],
            Some(groups) if groups.is_empty() => vec![state_note("extensions", "This extension adds no features VS Code lists.", None, cx).into_any_element()],
            Some(groups) => groups
                .into_iter()
                .map(|group| {
                    let count = group.items.len();
                    v_flex()
                        .gap_1()
                        .child(h_flex().gap_2().items_center().child(div().text_size(ui::kit::tokens::text_ui(cx)).font_weight(FontWeight::MEDIUM).text_color(palette.text).child(group.title)).child(meta_text(count.to_string(), cx)))
                        .child(
                            card(cx).children(group.items.into_iter().take(200).enumerate().map(|(position, (name, about))| {
                                h_flex()
                                    .px_3()
                                    .py_1p5()
                                    .gap_4()
                                    .when(position > 0, |row| row.border_t_1().border_color(palette.line))
                                    .child(div().w(px(280.)).flex_none().truncate().text_size(ui::kit::tokens::text_ui_sm(cx)).font_family(::theme::CODE_FONT).text_color(palette.text).child(name))
                                    .child(div().flex_1().min_w_0().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text_muted).child(about))
                            })),
                        )
                        .into_any_element()
                })
                .collect(),
        };
        div().id("ext-features").size_full().overflow_y_scrollbar().child(v_flex().px_5().py_4().gap_5().children(content)).into_any_element()
    }
}

/// A rating as five stars (rounded) and the number.
fn stars(rating: f64) -> String {
    let full = rating.round().clamp(0., 5.) as usize;
    format!("{}{} {rating:.1}", "★".repeat(full), "☆".repeat(5 - full))
}
