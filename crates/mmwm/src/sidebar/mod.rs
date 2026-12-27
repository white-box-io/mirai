//! The sidebar on the shell: New thread, Search, Needs you and History, then three tabs. Projects lists every
//! project with its open threads, Running the threads of the last two days by project, Archived the rest.

mod archived_tab;
mod footer;
mod hover_card;
mod nav_rows;
mod projects_tab;
mod running_tab;
mod tab_bar;
mod thread_actions;
mod thread_row;

use std::collections::HashSet;

use gpui_kit::component::v_flex;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde::{Deserialize, Serialize};
use ui::kit::tokens;

use crate::MmwmWindow;
use crate::look;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SidebarTab {
    Projects,
    #[default]
    Running,
    Archived,
}

pub struct SidebarState {
    pub tab: SidebarTab,
    /// Projects tab: the projects unfolded to their threads.
    open_projects: HashSet<String>,
    /// Archived tab: the projects showing all their threads.
    all_archived: HashSet<String>,
    /// The thread row under the mouse, and the one whose card shows once the mouse has rested on it.
    hovered: Option<String>,
    card_for: Option<String>,
    /// The row whose menu is open: it keeps its buttons and shows no card.
    menu_for: Option<String>,
    /// The row that was right-clicked, until the mouse comes back to a row.
    context_for: Option<String>,
    renaming: Option<thread_actions::Renaming>,
    /// The row asking "Delete this thread?".
    confirm_delete: Option<String>,
}

impl SidebarState {
    pub fn new(tab: SidebarTab) -> Self {
        Self { tab, open_projects: HashSet::new(), all_archived: HashSet::new(), hovered: None, card_for: None, menu_for: None, context_for: None, renaming: None, confirm_delete: None }
    }
}

/// Adds the key, or takes it out when it is there.
fn toggle(keys: &mut HashSet<String>, key: &str) {
    if !keys.remove(key) {
        keys.insert(key.to_string());
    }
}

/// A sidebar row's shape: 7 px corners, 8 px from both edges, text 16 px in; the selected one is filled and 500.
fn row_shape(id: impl Into<ElementId>, height: Option<Pixels>, selected: bool, cx: &App) -> Stateful<Div> {
    let hover = look::hover_fill(cx);
    div()
        .id(id)
        .flex()
        .w_full()
        .when_some(height, |row, height| row.h(height))
        .px(px(8.))
        .gap(px(8.))
        .items_center()
        .rounded(tokens::radius_md())
        .cursor_pointer()
        .text_color(if selected { look::ink(cx) } else { look::text_soft(cx) })
        .when(selected, |row| row.bg(look::selected_fill(cx)).font_weight(FontWeight::MEDIUM))
        .when(!selected, move |row| row.hover(move |style| style.bg(hover)))
}

impl MmwmWindow {
    pub(crate) fn render_sidebar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (key, list) = match self.sidebar.tab {
            SidebarTab::Projects => ("projects", self.render_projects_tab(cx).into_any_element()),
            SidebarTab::Running => ("running", self.render_running_tab(window, cx).into_any_element()),
            SidebarTab::Archived => ("archived", self.render_archived_tab(cx).into_any_element()),
        };
        let list = ui::motion::page_enter(div().w_full().child(list), SharedString::from(format!("mmwm-sidebar-{key}")));
        v_flex()
            .size_full()
            .child(self.render_nav_rows(cx))
            .child(self.render_tab_bar(cx))
            .child(div().id("mmwm-sidebar-list").flex_1().min_h_0().w_full().overflow_y_scroll().px(px(8.)).py(px(8.)).child(list))
            .child(self.render_footer(cx))
    }
}
