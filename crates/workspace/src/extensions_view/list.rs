//! The list on the left, like VS Code's Extensions side bar: a title with its actions, the search box, then the
//! INSTALLED section and the marketplace section (POPULAR without a search), each folding open and shut.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ui::kit::skeleton::skeleton;

use super::row::RowData;
use super::vscode::VsCodeResults;
use super::ExtensionsView;

pub(super) const LIST_WIDTH: Pixels = px(340.);

impl ExtensionsView {
    pub(super) fn render_list(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let installing_file = self.is_installing_vsix_file();
        let title = h_flex()
            .h(px(35.))
            .pl_4()
            .pr_1()
            .flex_none()
            .items_center()
            .justify_between()
            .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(theme.muted_foreground).child("EXTENSIONS"))
            .child(
                h_flex()
                    .gap_0p5()
                    .child(
                        Button::new("ext-refresh")
                            .ghost()
                            .xsmall()
                            .icon(ui::mirai_icon("refresh"))
                            .tooltip("Refresh")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.reload_vscode_installed(cx);
                                this.start_search(std::time::Duration::ZERO, cx);
                            })),
                    )
                    .child(
                        Button::new("ext-install-vsix")
                            .ghost()
                            .xsmall()
                            .icon(ui::mirai_icon("download"))
                            .tooltip(if installing_file { "Installing…" } else { "Install from VSIX…" })
                            .disabled(installing_file)
                            .on_click(cx.listener(|this, _, _, cx| this.pick_vsix_file(cx))),
                    ),
            );
        let search = div().px_3().pb_2().flex_none().child(Input::new(&self.search).small());
        let notice = self.notice.clone().map(|text| div().px_4().pb_2().text_xs().text_color(theme.muted_foreground).child(text));
        let installed_rows = self.installed_rows(cx);
        let installed_count = installed_rows.len();
        let installed_open = self.installed_open;
        let mut sections: Vec<AnyElement> = vec![self.section_header("ext-section-installed", "INSTALLED", Some(installed_count), installed_open, cx, |this| this.installed_open = !this.installed_open)];
        if installed_open {
            if installed_rows.is_empty() {
                sections.push(div().px_4().py_2().text_xs().text_color(theme.muted_foreground).child("Nothing installed matches.").into_any_element());
            }
            for row in installed_rows {
                sections.push(self.render_row(row, cx));
            }
        }
        let market_title = if self.query(cx).is_empty() { "POPULAR" } else { "OPEN VSX" };
        let market_open = self.market_open;
        sections.push(self.section_header("ext-section-market", market_title, None, market_open, cx, |this| this.market_open = !this.market_open));
        if market_open {
            sections.extend(self.render_market(cx));
        }
        v_flex()
            .w(LIST_WIDTH)
            .h_full()
            .flex_none()
            .border_r_1()
            .border_color(theme.border)
            .bg(ui::kit::tokens::surface(cx))
            .child(title)
            .child(search)
            .children(notice)
            .child(div().id("ext-list-scroll").flex_1().min_h_0().overflow_y_scrollbar().child(v_flex().w_full().pb_4().children(sections)))
            .into_any_element()
    }

    fn section_header(&self, id: &'static str, title: &'static str, count: Option<usize>, open: bool, cx: &mut Context<Self>, toggle: impl Fn(&mut Self) + 'static) -> AnyElement {
        let theme = cx.theme().clone();
        h_flex()
            .id(id)
            .h(px(22.))
            .px_2()
            .gap_1()
            .items_center()
            .cursor_pointer()
            .border_t_1()
            .border_color(theme.border)
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(theme.foreground)
            .child(div().w(px(12.)).text_color(theme.muted_foreground).child(if open { "▾" } else { "▸" }))
            .child(title)
            .child(div().flex_1())
            .when_some(count, |header, count| {
                header.child(div().px_1p5().rounded_full().bg(theme.secondary).text_color(theme.muted_foreground).child(count.to_string()))
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                toggle(this);
                cx.notify();
            }))
            .into_any_element()
    }

    fn installed_rows(&self, cx: &App) -> Vec<RowData> {
        let query = self.query(cx).to_lowercase();
        self.vscode
            .installed
            .iter()
            .filter(|extension| query.is_empty() || extension.display_name.to_lowercase().contains(&query) || extension.id.to_lowercase().contains(&query))
            .map(|extension| RowData {
                id: extension.id.clone(),
                name: extension.display_name.clone(),
                description: extension.description.clone(),
                publisher: if extension.publisher.is_empty() { extension.id.split('.').next().unwrap_or_default().to_owned() } else { extension.publisher.clone() },
                verified: false,
                version: extension.version.clone(),
                downloads: None,
                rating: None,
                icon_url: None,
                installed: true,
                disabled: self.is_disabled(&extension.id),
                update: self.updates.get(&extension.id.to_lowercase()).cloned(),
            })
            .collect()
    }

    fn render_market(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        match &self.vscode.results {
            VsCodeResults::Loading => (0..6)
                .map(|position| {
                    h_flex()
                        .h(px(72.))
                        .px_3()
                        .gap_2p5()
                        .child(skeleton(format!("ext-skeleton-icon-{position}"), px(42.), px(42.), cx))
                        .child(v_flex().gap_2().child(skeleton(format!("ext-skeleton-title-{position}"), px(160.), px(12.), cx)).child(skeleton(format!("ext-skeleton-line-{position}"), px(220.), px(10.), cx)))
                        .into_any_element()
                })
                .collect(),
            VsCodeResults::Failed(message) => vec![
                v_flex()
                    .px_4()
                    .py_3()
                    .gap_2()
                    .child(div().text_sm().text_color(theme.foreground).child("Could not reach Open VSX"))
                    .child(div().text_xs().text_color(theme.muted_foreground).child(message.clone()))
                    .child(Button::new("ext-retry").small().primary().label("Retry").on_click(cx.listener(|this, _, _, cx| this.start_search(std::time::Duration::ZERO, cx))))
                    .into_any_element(),
            ],
            VsCodeResults::Ready(listings) => {
                let total = listings.len();
                let rows: Vec<RowData> = listings
                    .iter()
                    .filter(|listing| !self.is_vscode_installed(&listing.id))
                    .take(self.shown)
                    .map(|listing| RowData {
                        id: listing.id.clone(),
                        name: if listing.display_name.is_empty() { listing.name.clone() } else { listing.display_name.clone() },
                        description: listing.description.clone(),
                        publisher: listing.namespace.clone(),
                        verified: listing.verified,
                        version: listing.version.clone(),
                        downloads: Some(listing.downloads),
                        rating: listing.rating,
                        icon_url: listing.icon_url.clone(),
                        installed: false,
                        disabled: false,
                        update: None,
                    })
                    .collect();
                if rows.is_empty() {
                    return vec![div().px_4().py_2().text_xs().text_color(theme.muted_foreground).child("No extensions found.").into_any_element()];
                }
                let mut elements: Vec<AnyElement> = rows.into_iter().map(|row| self.render_row(row, cx)).collect();
                if self.shown < total {
                    elements.push(div().px_3().py_2().child(Button::new("ext-show-more").small().outline().w_full().label("Show more").on_click(cx.listener(|this, _, _, cx| this.show_more(cx)))).into_any_element());
                }
                elements
            }
        }
    }
}
