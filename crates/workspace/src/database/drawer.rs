//! The right drawer: its frame, and the row details and columns it can hold. and pulls.

mod columns;
mod copy_row;
mod row;

use crate::database::prelude::*;
use crate::drawer::{side_header, state_note};
use ui::kit::shell::icon_button::small_icon_button;

const DRAWER_WIDTH: Pixels = px(320.);

fn drawer_title(content: DrawerContent) -> &'static str {
    match content {
        DrawerContent::None => "Details",
        DrawerContent::RowDetails(_) => "Row details",
        DrawerContent::Columns => "Columns",
        DrawerContent::Pulls => "Pulls and imports",
    }
}

fn drawer_hint(content: DrawerContent) -> &'static str {
    match content {
        DrawerContent::None => "Row details, columns and pulls open here.",
        DrawerContent::RowDetails(_) | DrawerContent::Columns | DrawerContent::Pulls => "",
    }
}

impl MiraiWindow {
    fn render_drawer_body(&self, content: DrawerContent, cx: &mut Context<Self>) -> AnyElement {
        match content {
            DrawerContent::RowDetails(index) => self.render_row_drawer(index, cx),
            DrawerContent::Columns => self.render_columns_drawer(cx),
            DrawerContent::Pulls => self.render_jobs_panel(cx).into_any_element(),
            DrawerContent::None => state_note("info", drawer_hint(content), None, cx).into_any_element(),
        }
    }

    pub(crate) fn db_render_drawer(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let line = ::theme::palette(cx).line;
        let content = self.mysql.page.drawer;
        v_flex()
            .w(DRAWER_WIDTH)
            .flex_none()
            .h_full()
            .border_l_1()
            .border_color(line)
            .child(
                side_header(drawer_title(content), cx)
                    .border_b_1()
                    .border_color(line)
                    .child(small_icon_button("db-drawer-close", "close", cx).tooltip("Close drawer").on_click(cx.listener(|this, _, _, cx| this.db_toggle_drawer(cx)))),
            )
            .child(div().flex_1().min_h_0().child(self.render_drawer_body(content, cx)))
    }
}
