use super::*;
use ui::kit::sidebar::{SidebarRowSize, square_sidebar_row};
use ui::kit::tokens::{ICON_12, ICON_16, border, text_ui, text_ui_xs};

pub(super) const NAV_WIDTH: f32 = 248.;
const SEARCH_HINT: &str = "ctrl ,";

impl MiraiWindow {
    pub(super) fn render_settings_nav(&mut self, tab: SettingsTab, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let query = self.settings_inputs.search.read(cx).value().trim().to_lowercase();
        let hint = div().font_family(theme.mono_font_family.clone()).text_size(text_ui_xs(cx)).text_color(theme.muted_foreground).child(SEARCH_HINT);
        let search = div().flex_none().p_3().child(Input::new(&self.settings_inputs.search).cleanable(true).prefix(Icon::new(ui::mirai_icon("search")).size(ICON_12)).suffix(hint));
        let mut list = v_flex().id("settings-nav-list").flex_1().min_h_0().overflow_y_scrollbar().px_2().pb_2();
        let mut matched_any = false;
        for (group, entries) in NAV {
            let visible = pages_matching(entries, &query);
            if visible.is_empty() {
                continue;
            }
            matched_any = true;
            let mut section = v_flex().gap_px().mt_3().child(self.render_nav_group_label(group, cx));
            for entry in &visible {
                let (page, label, icon) = **entry;
                section = section.child(self.render_nav_row(page == tab, page, label, icon, window, cx));
            }
            list = list.child(section);
        }
        if !matched_any {
            list = list.child(div().px_2().pt_1().text_size(text_ui(cx)).text_color(theme.muted_foreground).child("No matching pages."));
        }
        let version = crate::status_bar::app_version().unwrap_or_default();
        v_flex()
            .w(px(NAV_WIDTH))
            .flex_none()
            .h_full()
            .border_r_1()
            .border_color(border(cx))
            .bg(theme.sidebar)
            .child(search)
            .child(list)
            .child(div().flex_none().px_4().py_2().text_size(text_ui_xs(cx)).text_color(theme.muted_foreground).child(format!("Mirai {version}")))
    }

    fn render_nav_group_label(&self, group: &'static str, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        div().px_2().py_1().font_family(theme.mono_font_family.clone()).text_size(text_ui_xs(cx)).text_color(theme.muted_foreground).child(group.to_uppercase())
    }

    fn render_nav_row(&self, active: bool, page: SettingsTab, label: &'static str, icon: &'static str, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        square_sidebar_row(format!("settings-tab-{label}"), SidebarRowSize::Default, active, window, cx)
            .child(Icon::new(ui::mirai_icon(icon)).size(ICON_16).flex_none())
            .child(div().min_w_0().truncate().child(label))
            .on_click(cx.listener(move |this, _, _, cx| {
                crate::settings_view::refresh_icon_theme_names();
                if page == SettingsTab::Projects {
                    this.reload_project_page(cx);
                }
                this.open_settings(page, cx)
            }))
    }
}

/// The pages of a group whose name or keywords hold the query. A `@modified` query keeps every page.
pub(super) fn pages_matching(entries: &'static [NavEntry], query: &str) -> Vec<&'static NavEntry> {
    entries
        .iter()
        .filter(|(page, label, _)| query.is_empty() || query.starts_with(ui::kit::settings::search::MODIFIED_FILTER) || label.to_lowercase().contains(query) || crate::settings_view::tab_keywords(*page).contains(query))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn an_empty_query_keeps_every_page() {
        let all: usize = NAV.iter().map(|(_, entries)| pages_matching(entries, "").len()).sum();
        assert_eq!(all, 19);
    }

    #[::core::prelude::v1::test]
    fn a_query_keeps_pages_by_name_or_keyword() {
        let editor: Vec<&str> = NAV.iter().flat_map(|(_, entries)| pages_matching(entries, "editor")).map(|(_, label, _)| *label).collect();
        assert!(editor.contains(&"Editor"));
        assert!(!editor.contains(&"Voice"));
        let wrap: Vec<&str> = NAV.iter().flat_map(|(_, entries)| pages_matching(entries, "word wrap")).map(|(_, label, _)| *label).collect();
        assert_eq!(wrap, vec!["Editor"]);
    }

    #[::core::prelude::v1::test]
    fn modified_keeps_every_page() {
        let all: usize = NAV.iter().map(|(_, entries)| pages_matching(entries, "@modified").len()).sum();
        assert_eq!(all, 19);
    }
}
