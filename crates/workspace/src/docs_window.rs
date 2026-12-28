//! Mirai's docs in their own window: topics on the left, the page in the middle, its headings on the right.
//! Pages are the Markdown files in `docs/`, built into mirai.exe.

use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::text::TextView;
use gpui_kit::component::{ActiveTheme as _, TitleBar, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

const PAGE_FILES: [&str; 17] = [
    include_str!("../../../docs/01-welcome.md"),
    include_str!("../../../docs/16-how-to.md"),
    include_str!("../../../docs/02-workspaces-projects.md"),
    include_str!("../../../docs/03-threads-workers.md"),
    include_str!("../../../docs/04-leader-panel.md"),
    include_str!("../../../docs/05-mirai-mcp.md"),
    include_str!("../../../docs/06-board-review.md"),
    include_str!("../../../docs/07-editor-file-tree.md"),
    include_str!("../../../docs/17-vscode-extensions.md"),
    include_str!("../../../docs/08-servers-office-tools.md"),
    include_str!("../../../docs/09-database.md"),
    include_str!("../../../docs/10-agents-accounts.md"),
    include_str!("../../../docs/11-usage-schedules.md"),
    include_str!("../../../docs/12-settings.md"),
    include_str!("../../../docs/13-shortcuts.md"),
    include_str!("../../../docs/14-files-cli.md"),
    include_str!("../../../docs/15-troubleshooting.md"),
];

const NAV_WIDTH: Pixels = px(230.);
const TOC_WIDTH: Pixels = px(210.);
const PAGE_MAX_WIDTH: Pixels = px(760.);

/// One `##` part of a page; the first part is the page title and its intro.
#[derive(Debug, PartialEq)]
struct Section {
    heading: String,
    markdown: String,
}

#[derive(Debug)]
struct DocPage {
    title: String,
    sections: Vec<Section>,
}

fn parse_page(text: &str) -> DocPage {
    let mut sections: Vec<Section> = Vec::new();
    let mut title = String::new();
    let mut in_code = false;
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            in_code = !in_code;
        }
        let heading = (!in_code).then(|| line.strip_prefix("## ")).flatten();
        if title.is_empty() && !in_code && let Some(page_title) = line.strip_prefix("# ") {
            title = page_title.trim().to_string();
            sections.push(Section { heading: title.clone(), markdown: String::new() });
        } else if let Some(heading) = heading {
            sections.push(Section { heading: heading.trim().to_string(), markdown: String::new() });
        }
        if sections.is_empty() {
            sections.push(Section { heading: String::new(), markdown: String::new() });
        }
        let section = sections.last_mut().expect("a section exists");
        section.markdown.push_str(line);
        section.markdown.push('\n');
    }
    DocPage { title, sections }
}

struct DocsWindowHandle(AnyWindowHandle);

impl Global for DocsWindowHandle {}

pub struct DocsWindow {
    pages: Vec<DocPage>,
    active: usize,
    scroll: ScrollHandle,
}

impl DocsWindow {
    fn new() -> Self {
        Self { pages: PAGE_FILES.iter().map(|text| parse_page(text)).collect(), active: 0, scroll: ScrollHandle::new() }
    }

    fn show_page(&mut self, index: usize, cx: &mut Context<Self>) {
        self.active = index;
        self.scroll.set_offset(point(px(0.), px(0.)));
        cx.notify();
    }

    fn render_nav(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let (hover, selected, soft) = (::theme::palette(cx).hover, ::theme::palette(cx).active, ::theme::palette(cx).text_soft);
        let mut nav = v_flex().id("docs-nav").w(NAV_WIDTH).flex_none().h_full().overflow_y_scrollbar().p_2().gap_0p5().border_r_1().border_color(theme.border);
        for (index, page) in self.pages.iter().enumerate() {
            let active = index == self.active;
            nav = nav.child(
                div()
                    .id(("docs-page", index))
                    .h(px(30.))
                    .flex()
                    .items_center()
                    .px_2p5()
                    .rounded(ui::kit::tokens::radius_lg())
                    .text_size(ui::kit::tokens::text_ui(cx))
                    .text_color(soft)
                    .cursor_pointer()
                    .truncate()
                    .when(active, |row| row.bg(selected).text_color(theme.foreground).font_weight(FontWeight::MEDIUM))
                    .hover(move |style| style.bg(hover))
                    .child(page.title.clone())
                    .on_click(cx.listener(move |this, _, _, cx| this.show_page(index, cx))),
            );
        }
        nav
    }

    fn render_page(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let page = &self.pages[self.active];
        let sections: Vec<AnyElement> = page
            .sections
            .iter()
            .enumerate()
            .map(|(index, section)| {
                div()
                    .w_full()
                    .max_w(PAGE_MAX_WIDTH)
                    .pb_4()
                    .child(TextView::markdown(SharedString::from(format!("docs-{}-{index}", self.active)), section.markdown.clone()).selectable(true).text_size(ui::kit::tokens::text_ui(cx)))
                    .into_any_element()
            })
            .collect();
        div().relative().flex_1().min_w_0().h_full().bg(cx.theme().background).child(div().id("docs-body").size_full().overflow_y_scroll().track_scroll(&self.scroll).px_8().py_6().child(ui::motion::page_enter(div().w_full().children(sections), SharedString::from(format!("docs-page-enter-{}", self.active))))).vertical_scrollbar(&self.scroll)
    }

    fn render_toc(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let mut toc = v_flex()
            .id("docs-toc")
            .w(TOC_WIDTH)
            .flex_none()
            .h_full()
            .overflow_y_scrollbar()
            .p_3()
            .gap_1()
            .border_l_1()
            .border_color(theme.border)
            .child(div().pb_1().text_size(ui::kit::tokens::text_ui_sm(cx)).font_weight(FontWeight::MEDIUM).text_color(theme.muted_foreground).child("On this page"));
        for (index, section) in self.pages[self.active].sections.iter().enumerate() {
            let scroll = self.scroll.clone();
            toc = toc.child(
                div()
                    .id(("docs-toc-item", index))
                    .text_size(ui::kit::tokens::text_ui_sm(cx))
                    .cursor_pointer()
                    .truncate()
                    .when(index > 0, |item| item.pl_2())
                    .text_color(theme.muted_foreground)
                    .hover(|style| style.text_color(theme.foreground))
                    .child(section.heading.clone())
                    .on_click(move |_, _, _| scroll.scroll_to_top_of_item(index)),
            );
        }
        toc
    }
}

impl Render for DocsWindow {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(TitleBar::new().child(div().px_2().text_size(ui::kit::tokens::text_ui(cx)).font_weight(FontWeight::MEDIUM).child("Mirai docs")))
            .child(h_flex().flex_1().min_h_0().child(self.render_nav(cx)).child(self.render_page(cx)).child(self.render_toc(cx)))
    }
}

/// Opens the docs window, or brings it to the front when it is already open.
pub fn open_docs_window(cx: &mut App) {
    if let Some(DocsWindowHandle(handle)) = cx.try_global::<DocsWindowHandle>()
        && handle.update(cx, |_, window, _| window.activate_window()).is_ok()
    {
        return;
    }
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::centered(size(px(1180.), px(800.)), cx)),
        window_min_size: Some(size(px(720.), px(420.))),
        app_id: Some("mirai-docs".into()),
        ..TitleBar::window_options()
    };
    if let Ok((handle, _)) = gpui_kit::open_window(options, cx, |window, cx| {
        window.set_window_title("Mirai docs");
        cx.new(|_| DocsWindow::new())
    }) {
        cx.set_global(DocsWindowHandle(handle));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn splits_at_second_level_headings_outside_code() {
        let page = parse_page("# Title\nintro\n## One\na\n```\n## not a heading\n```\n## Two\nb\n");
        assert_eq!(page.title, "Title");
        let headings: Vec<&str> = page.sections.iter().map(|section| section.heading.as_str()).collect();
        assert_eq!(headings, ["Title", "One", "Two"]);
        assert!(page.sections[1].markdown.contains("## not a heading"));
    }

    #[::core::prelude::v1::test]
    fn every_page_has_a_title() {
        for text in PAGE_FILES {
            assert!(!parse_page(text).title.is_empty());
        }
    }
}
