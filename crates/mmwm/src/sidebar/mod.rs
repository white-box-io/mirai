//! The left sidebar on the shell: New thread, Needs you, History, the projects with their threads,
//! and the footer. Quota lives in Settings, not here.

mod footer;
mod hover_card;
mod nav_rows;
mod project_group;
mod thread_row;

pub(crate) use thread_row::{status_ring, unread_dot};

use gpui_kit::component::v_flex;
use gpui_kit::*;

use crate::MmwmWindow;
use crate::look;

impl MmwmWindow {
    pub(crate) fn render_sidebar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let projects = self.render_project_list(window, cx);
        v_flex()
            .w(look::SIDEBAR_WIDTH)
            .flex_none()
            .h_full()
            .px(px(8.))
            .pb(px(8.))
            .child(self.render_nav_rows(cx))
            .child(self.render_projects_heading(cx))
            .child(div().id("mmwm-projects").flex_1().min_h_0().overflow_y_scroll().child(projects))
            .child(self.render_footer(cx))
    }
}
