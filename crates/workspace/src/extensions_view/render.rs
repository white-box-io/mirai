use extensions::{format_count, provides_label};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, h_flex, v_flex};
use gpui_kit::*;
use ui::kit::settings::{LineTone, SETTINGS_CONTENT_WIDTH_WIDE, settings_card, settings_empty_state, settings_line, settings_list_row, settings_page_header};
use ui::kit::skeleton::skeleton;

use super::vscode::{VsCodeResults, busy_key};
use super::{CloseExtensions, ExtensionsView, PAGE_SIZE, Results, Source, Tab};

struct Row {
    id: String,
    name: String,
    version: String,
    description: String,
    provides: Vec<String>,
    downloads: Option<u64>,
    /// From Open VSX rather than Zed's registry.
    vscode: bool,
}

impl Render for ExtensionsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let close = Button::new("ext-close").ghost().label("Close").icon(ui::mirai_icon("close")).on_click(cx.listener(|_, _, _, cx| cx.emit(CloseExtensions)));
        let sources = h_flex().gap_1().child(self.source_button("ext-source-zed", "Zed", Source::Zed, cx)).child(self.source_button("ext-source-vscode", "VS Code", Source::VsCode, cx));
        let tabs = h_flex().gap_2().child(sources).child(self.tab_button("ext-tab-all", "All", Tab::All, cx)).child(self.tab_button("ext-tab-installed", "Installed", Tab::Installed, cx)).child(close);
        let subtitle = match self.source {
            Source::Zed => "Themes, icon themes and languages from Zed's registry.",
            Source::VsCode => "Themes, snippets, languages and syntax colours from VS Code extensions on Open VSX. Extension code doesn't run in Mirai yet.",
        };
        let header = settings_page_header("Extensions", subtitle, tabs, cx);
        let mut page = v_flex().w_full().max_w(SETTINGS_CONTENT_WIDTH_WIDE).p_5().gap_4().child(header).child(Input::new(&self.search));
        if let Some(notice) = self.notice.clone() {
            page = page.child(settings_line(notice, LineTone::Muted, cx));
        }
        page = page.child(self.render_body(cx));
        div().id("extensions-page").size_full().overflow_y_scrollbar().bg(theme.background).child(page)
    }
}

impl ExtensionsView {
    fn source_button(&self, id: &'static str, label: &'static str, source: Source, cx: &mut Context<Self>) -> Button {
        let button = Button::new(id).label(label);
        let button = if self.source == source { button.primary() } else { button.ghost() };
        button.on_click(cx.listener(move |this, _, _, cx| this.set_source(source, cx)))
    }

    fn tab_button(&self, id: &'static str, label: &'static str, tab: Tab, cx: &mut Context<Self>) -> Button {
        let button = Button::new(id).label(label);
        let button = if self.tab == tab { button.primary() } else { button.outline() };
        button.on_click(cx.listener(move |this, _, _, cx| this.set_tab(tab, cx)))
    }

    fn render_body(&mut self, cx: &mut Context<Self>) -> AnyElement {
        if self.source == Source::VsCode {
            return self.render_vscode_body(cx);
        }
        if self.tab == Tab::Installed {
            let rows = self.installed_rows(cx);
            let total = rows.len();
            let shown = rows.into_iter().skip(self.page * PAGE_SIZE).take(PAGE_SIZE).collect();
            return self.render_page(shown, total, cx);
        }
        match &self.results {
            Results::Loading => self.render_skeleton(cx),
            Results::Failed(message) => {
                let retry = Button::new("ext-retry").primary().label("Retry").icon(ui::mirai_icon("refresh")).on_click(cx.listener(|this, _, _, cx| this.start_search(std::time::Duration::ZERO, cx)));
                v_flex().gap_3().items_center().child(settings_empty_state("Could not reach the registry", message.clone(), cx)).child(retry).into_any_element()
            }
            Results::Ready(entries) => {
                let total = entries.len();
                let rows = entries.iter().skip(self.page * PAGE_SIZE).take(PAGE_SIZE).map(|entry| Row { id: entry.id.clone(), name: entry.name.clone(), version: entry.version.clone(), description: entry.description.clone().unwrap_or_default(), provides: entry.provides.clone(), downloads: Some(entry.download_count), vscode: false }).collect();
                self.render_page(rows, total, cx)
            }
        }
    }

    fn installed_rows(&self, cx: &App) -> Vec<Row> {
        let query = self.query(cx).to_lowercase();
        let matches = |manifest: &extensions::Manifest| query.is_empty() || manifest.name.to_lowercase().contains(&query) || manifest.id.to_lowercase().contains(&query);
        self.installed
            .iter()
            .filter(|manifest| matches(manifest))
            .map(|manifest| Row { id: manifest.id.clone(), name: manifest.name.clone(), version: manifest.version.clone(), description: manifest.description.clone().unwrap_or_default(), provides: manifest.provides(), downloads: None, vscode: false })
            .collect()
    }

    fn render_vscode_body(&mut self, cx: &mut Context<Self>) -> AnyElement {
        if self.tab == Tab::Installed {
            let query = self.query(cx).to_lowercase();
            let rows: Vec<Row> = self
                .vscode
                .installed
                .iter()
                .filter(|extension| query.is_empty() || extension.display_name.to_lowercase().contains(&query) || extension.id.to_lowercase().contains(&query))
                .map(|extension| Row { id: extension.id.clone(), name: extension.display_name.clone(), version: extension.version.clone(), description: extension.description.clone(), provides: extension.contributes.kinds(), downloads: None, vscode: true })
                .collect();
            let total = rows.len();
            let shown = rows.into_iter().skip(self.page * PAGE_SIZE).take(PAGE_SIZE).collect();
            return self.render_page(shown, total, cx);
        }
        match &self.vscode.results {
            VsCodeResults::Loading => self.render_skeleton(cx),
            VsCodeResults::Failed(message) => {
                let retry = Button::new("ext-vscode-retry").primary().label("Retry").icon(ui::mirai_icon("refresh")).on_click(cx.listener(|this, _, _, cx| this.start_search(std::time::Duration::ZERO, cx)));
                v_flex().gap_3().items_center().child(settings_empty_state("Could not reach Open VSX", message.clone(), cx)).child(retry).into_any_element()
            }
            VsCodeResults::Ready(listings) => {
                let total = listings.len();
                let rows = listings
                    .iter()
                    .skip(self.page * PAGE_SIZE)
                    .take(PAGE_SIZE)
                    .map(|listing| {
                        let name = if listing.display_name.is_empty() { listing.name.clone() } else { listing.display_name.clone() };
                        Row { id: listing.id.clone(), name, version: listing.version.clone(), description: listing.description.clone(), provides: Vec::new(), downloads: Some(listing.downloads), vscode: true }
                    })
                    .collect();
                self.render_page(rows, total, cx)
            }
        }
    }

    fn render_skeleton(&self, cx: &App) -> AnyElement {
        let rows = (0..5)
            .map(|position| {
                v_flex()
                    .gap_2()
                    .p_3()
                    .child(skeleton(format!("ext-skeleton-title-{position}"), px(180.), px(14.), cx))
                    .child(skeleton(format!("ext-skeleton-line-{position}"), px(360.), px(12.), cx))
                    .into_any_element()
            })
            .collect();
        settings_card(rows, cx).into_any_element()
    }

    /// One page of rows, with the pager under it when there is more than one page.
    fn render_page(&self, rows: Vec<Row>, total: usize, cx: &mut Context<Self>) -> AnyElement {
        let list = self.render_rows(rows, cx);
        if total <= PAGE_SIZE {
            return list;
        }
        v_flex().gap_3().child(list).child(self.render_pager(total, cx)).into_any_element()
    }

    fn render_pager(&self, total: usize, cx: &mut Context<Self>) -> AnyElement {
        let last_page = (total - 1) / PAGE_SIZE;
        let first_row = self.page * PAGE_SIZE + 1;
        let last_row = ((self.page + 1) * PAGE_SIZE).min(total);
        let page = self.page;
        let previous = Button::new("ext-page-previous").outline().label("Previous").disabled(page == 0).on_click(cx.listener(move |this, _, _, cx| this.set_page(page.saturating_sub(1), cx)));
        let next = Button::new("ext-page-next").outline().label("Next").disabled(page >= last_page).on_click(cx.listener(move |this, _, _, cx| this.set_page((page + 1).min(last_page), cx)));
        let summary = format!("{first_row}–{last_row} of {}", format_count(total as u64));
        h_flex().justify_between().items_center().child(settings_line(summary, LineTone::Muted, cx)).child(h_flex().gap_2().child(previous).child(next)).into_any_element()
    }

    fn render_rows(&self, rows: Vec<Row>, cx: &mut Context<Self>) -> AnyElement {
        if rows.is_empty() {
            let (title, hint) = if self.tab == Tab::Installed { ("Nothing installed", "Install an extension from the All tab.") } else { ("No extensions found", "Try another search.") };
            return settings_empty_state(title, hint, cx).into_any_element();
        }
        let items = rows.into_iter().map(|row| self.render_row(row, cx)).collect();
        settings_card(items, cx).into_any_element()
    }

    fn render_row(&self, row: Row, cx: &mut Context<Self>) -> AnyElement {
        let mut facts = vec![format!("v{}", row.version)];
        if !row.provides.is_empty() {
            facts.push(format!("Provides: {}", provides_label(&row.provides)));
        }
        if let Some(downloads) = row.downloads {
            facts.push(format!("{} downloads", format_count(downloads)));
        }
        let mut lines = Vec::new();
        if !row.description.is_empty() {
            lines.push(settings_line(row.description.clone(), LineTone::Muted, cx));
        }
        lines.push(settings_line(facts.join(" · "), LineTone::Muted, cx));
        let actions = if row.vscode { self.render_vscode_actions(&row.id, cx) } else { self.render_actions(&row.id, cx) };
        settings_list_row(None, row.name, lines, actions, cx).into_any_element()
    }

    fn render_actions(&self, id: &str, cx: &mut Context<Self>) -> AnyElement {
        let installed = self.is_installed(id);
        let button_id = SharedString::from(format!("ext-action-{id}"));
        if self.busy.contains(id) {
            let label = if installed { "Removing…" } else { "Installing…" };
            return Button::new(button_id).outline().label(label).disabled(true).into_any_element();
        }
        let extension_id = id.to_string();
        if installed {
            let remove = Button::new(button_id).outline().label("Uninstall").on_click(cx.listener(move |this, _, _, cx| this.uninstall(extension_id.clone(), cx)));
            return h_flex().gap_2().items_center().child(settings_line("Installed ✓", LineTone::Muted, cx)).child(remove).into_any_element();
        }
        Button::new(button_id).primary().label("Install").on_click(cx.listener(move |this, _, _, cx| this.install(extension_id.clone(), cx))).into_any_element()
    }

    fn render_vscode_actions(&self, id: &str, cx: &mut Context<Self>) -> AnyElement {
        let installed = self.is_vscode_installed(id);
        let button_id = SharedString::from(format!("ext-vscode-action-{id}"));
        if self.busy.contains(&busy_key(id)) {
            let label = if installed { "Removing…" } else { "Installing…" };
            return Button::new(button_id).outline().label(label).disabled(true).into_any_element();
        }
        let extension_id = id.to_string();
        if installed {
            let remove = Button::new(button_id).outline().label("Uninstall").on_click(cx.listener(move |this, _, _, cx| this.uninstall_vscode(extension_id.clone(), cx)));
            return h_flex().gap_2().items_center().child(settings_line("Installed ✓", LineTone::Muted, cx)).child(remove).into_any_element();
        }
        Button::new(button_id).primary().label("Install").on_click(cx.listener(move |this, _, _, cx| this.install_vscode(extension_id.clone(), cx))).into_any_element()
    }
}
