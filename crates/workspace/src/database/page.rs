use crate::database::prelude::*;

const ACTIVITY_REFRESH: std::time::Duration = std::time::Duration::from_secs(1);

impl MiraiWindow {
    pub(crate) fn open_database(&mut self, cx: &mut Context<Self>) {
        self.page = crate::Page::Database;
        self.mysql.focus_page_pending = true;
        self.watch_query_log(cx);
        cx.notify();
    }

    /// While the Database page is open, redraws once a second only if a new query was logged.
    fn watch_query_log(&mut self, cx: &mut Context<Self>) {
        if self.mysql.watching {
            return;
        }
        self.mysql.watching = true;
        cx.spawn(async move |this, cx| {
            let mut seen = office::mysql::query_log_version();
            loop {
                cx.background_executor().timer(ACTIVITY_REFRESH).await;
                let keep_going = this
                    .update(cx, |this, cx| {
                        if this.page != crate::Page::Database {
                            this.mysql.watching = false;
                            return false;
                        }
                        let now = office::mysql::query_log_version();
                        if now != seen {
                            seen = now;
                            cx.notify();
                        }
                        true
                    })
                    .unwrap_or(false);
                if !keep_going {
                    break;
                }
            }
        })
        .detach();
    }

    /// The Database page, opened from the activity bar: top bar, tab row, then sidebar, tab body and drawer.
    pub(crate) fn render_database_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        self.sync_database_pickers(window, cx);
        if std::mem::take(&mut self.mysql.focus_page_pending) && !self.mysql.page_focus.contains_focused(window, cx) {
            self.mysql.page_focus.focus(window, cx);
        }
        let palette = ::theme::palette(cx);
        let (sidebar_open, drawer_open) = (self.mysql.page.prefs.sidebar_open, self.mysql.page.prefs.drawer_open);
        let sidebar = sidebar_open.then(|| self.db_render_sidebar(cx));
        let drawer = drawer_open.then(|| self.db_render_drawer(cx));
        let page = v_flex().id("database-page").key_context(super::templates::keys::PAGE_CONTEXT).track_focus(&self.mysql.page_focus);
        super::templates::keys::with_page_actions(page, cx)
            .size_full()
            .bg(palette.panel)
            .text_color(palette.text)
            .child(self.render_top_bar(cx))
            .child(self.render_tab_row(cx))
            .child(h_flex().flex_1().min_h_0().w_full().children(sidebar).child(self.render_tab_content(cx)).children(drawer))
    }
}
