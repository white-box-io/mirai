//! The column beside the README, as in VS Code's extension editor: Installation, Marketplace, Categories and
//! Resources.

use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;

use super::ExtensionsView;

const SIDE_WIDTH: Pixels = px(270.);

/// A byte count as VS Code writes it (`12.4 MB`).
fn format_size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut size = bytes as f64;
    let mut unit = 0;
    while size >= 1024. && unit < UNITS.len() - 1 {
        size /= 1024.;
        unit += 1;
    }
    if unit == 0 { format!("{bytes} B") } else { format!("{size:.2} {}", UNITS[unit]) }
}

/// The date part of an ISO time.
fn short_date(iso: &str) -> String {
    iso.split('T').next().unwrap_or(iso).to_owned()
}

impl ExtensionsView {
    pub(super) fn render_detail_side(&self, cx: &mut Context<Self>) -> AnyElement {
        let palette = ::theme::palette(cx);
        let Some(detail) = self.selected.as_ref() else { return div().into_any_element() };
        let market = detail.market.as_ref().and_then(|market| market.as_ref().ok());
        let local = self.installed(&detail.id);
        let fact = |label: &str, value: String| {
            h_flex().gap_2().text_size(ui::kit::tokens::text_ui_sm(cx)).child(div().w(px(100.)).flex_none().text_color(palette.text_muted).child(label.to_owned())).child(div().flex_1().min_w_0().truncate().text_color(palette.text).child(value))
        };
        let title = |text: &str| div().pt_3().pb_1().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text_muted).child(text.to_owned());
        let mut column = v_flex().gap_1();
        if let Some(extension) = local {
            column = column.child(title("Installation")).child(fact("Identifier", extension.id.to_lowercase())).child(fact("Version", extension.version.clone()));
            if let Some(size) = detail.size {
                column = column.child(fact("Size", format_size(size)));
            }
        }
        if let Some(details) = market {
            column = column.child(title("Marketplace")).child(fact("Published", details.publisher.clone()));
            if !details.released.is_empty() {
                column = column.child(fact("Last Released", short_date(&details.released)));
            }
            if !details.license.is_empty() {
                column = column.child(fact("License", details.license.clone()));
            }
        } else if matches!(detail.market, Some(Err(_))) {
            column = column.child(title("Marketplace")).child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text_muted).child("Not found on Open VSX."));
        }
        let categories = market.map(|details| details.categories.clone()).filter(|categories| !categories.is_empty()).or_else(|| local.map(|extension| extension.categories.clone())).unwrap_or_default();
        if !categories.is_empty() {
            let chips = h_flex().flex_wrap().gap_1().children(categories.into_iter().map(|category| div().px_1p5().py_0p5().rounded(ui::kit::tokens::radius_md()).bg(palette.field).text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text).child(category)));
            column = column.child(title("Categories")).child(chips);
        }
        let mut links: Vec<(&'static str, String)> = Vec::new();
        if let Some((namespace, name)) = detail.id.split_once('.') {
            links.push(("Marketplace", format!("https://open-vsx.org/extension/{namespace}/{name}")));
        }
        let repository = market.and_then(|details| details.repository.clone()).or_else(|| local.and_then(|extension| extension.repository.clone()));
        let homepage = market.and_then(|details| details.homepage.clone()).or_else(|| local.and_then(|extension| extension.homepage.clone()));
        if let Some(url) = repository {
            links.push(("Repository", url));
        }
        if let Some(url) = homepage {
            links.push(("Homepage", url));
        }
        if let Some(url) = market.and_then(|details| details.bugs.clone()) {
            links.push(("Issues", url));
        }
        if let Some(extension) = local {
            links.push(("Open Folder", extension.folder.display().to_string()));
        }
        if !links.is_empty() {
            column = column.child(title("Resources"));
            for (label, target) in links {
                let id = SharedString::from(format!("ext-link-{label}"));
                column = column.child(
                    div()
                        .id(id)
                        .text_size(ui::kit::tokens::text_ui_sm(cx))
                        .text_color(palette.link)
                        .cursor_pointer()
                        .hover(|link| link.underline())
                        .child(label)
                        .on_click(move |_, _, cx| {
                            if target.starts_with("http") {
                                cx.open_url(&target);
                            } else {
                                cx.reveal_path(std::path::Path::new(&target));
                            }
                        }),
                );
            }
        }
        div().id("ext-detail-side").w(SIDE_WIDTH).flex_none().h_full().border_l_1().border_color(palette.line).overflow_y_scrollbar().child(div().px_4().py_2().child(column)).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{format_size, short_date};

    #[::core::prelude::v1::test]
    fn sizes_and_dates_read_like_vs_code() {
        assert_eq!(format_size(512), "512 B");
        assert_eq!(format_size(13_000_000), "12.40 MB");
        assert_eq!(short_date("2026-12-18T10:00:00Z"), "2026-12-18");
    }
}
