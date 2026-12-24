use super::*;
use ui::kit::shell::sidebar_chrome::{no_threads_row, sidebar_header, sidebar_header_button};

impl MiraiWindow {
    pub(crate) fn render_sidebar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let search = self.search.read(cx).value().to_string();
        let layout = self.sidebar_layout(&search);
        let SidebarLayout { pinned, rows, shown_counts, .. } = &*layout;
        self.picked_threads.retain(|id| self.visible_thread_order.contains(id));
        let theme = cx.theme().clone();
        let mut list = v_flex()
            .id("sidebar-list")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.sidebar_scroll)
            .px_1p5()
            .pb_1p5()
            .gap(synara::SIDEBAR_ROW_GAP)
            .probe("sidebar", "panel", "threads");
        if !pinned.is_empty() {
            list = list.child(section_title("Pinned", &theme, cx));
            for thread in pinned {
                list = list.child(self.render_thread_row(thread, true, window, cx));
            }
        }
        let focus = self.is_focus_mode(&search);
        // The sort menu lives in the header; only select mode keeps a row here, for "N selected".
        if self.select_mode {
            list = list.child(self.render_select_toolbar(cx));
        }
        if rows.is_empty() {
            list = list.child(muted_row(if !search.is_empty() { "Nothing matches." } else if focus { "No threads yet. Press + to start one." } else { "No projects yet. Use the project menu to add a folder." }, cx).py_2());
        }
        for (project, &shown) in rows.iter().zip(shown_counts) {
            if !focus {
                list = list.child(self.render_project_heading(project, window, cx));
            }
            if project.folded && !focus {
                continue;
            }
            for block in &project.grouped {
                list = list.child(self.render_group_heading(block, window, cx));
                if !self.is_group_folded(&block.group.id) {
                    for thread in &block.threads {
                        list = list.child(self.render_thread_row(thread, false, window, cx));
                    }
                }
            }
            for thread in project.threads.iter().take(shown) {
                list = list.child(self.render_thread_row(thread, false, window, cx));
            }
            if project.threads.len() > shown {
                list = list.child(self.render_show_more_row(&project.folder, project.threads.len() - shown, true, window, cx));
            } else if !focus && project.threads.len() > THREADS_BEFORE_SHOW_MORE && self.is_thread_list_expanded(&project.folder) {
                list = list.child(self.render_show_more_row(&project.folder, 0, false, window, cx));
            }
            if project.threads.is_empty() && project.grouped.is_empty() {
                list = list.child(no_threads_row(SIDEBAR_THREAD_INDENT, &theme, cx));
            }
        }

        let header_buttons = vec![
            sidebar_header_button("sidebar-new-thread", "plus", "New thread  Ctrl N", &theme).on_click(cx.listener(|this, _, _, cx| this.new_thread(None, cx))).into_any_element(),
            self.render_sort_button(cx),
            sidebar_header_button("sidebar-search", "search", "Search threads", &theme)
                .on_click(cx.listener(|this, _, window, cx| {
                    if this.sidebar_search_open {
                        this.close_sidebar_search(window, cx);
                    } else {
                        this.open_sidebar_search(window, cx);
                    }
                }))
                .into_any_element(),
        ];
        // Projects and workspaces are switched only from the title bar menu.
        // pl(2px) puts "Threads" on the same left edge as the rows' icons (header pl_3 vs list px_1p5 + row pl_2).
        let header = sidebar_header(div().pl(px(2.)).text_color(theme.muted_foreground).child("Threads"), header_buttons);
        v_flex()
            .size_full()
            .bg(theme.background)
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| this.sidebar_key(event, window, cx)))
            .child(header)
            .when(self.sidebar_search_open, |column| column.child(div().px_1p5().pb_1().child(gpui_kit::component::input::Input::new(&self.search).cleanable(true))))
            .child(div().relative().flex_1().min_h_0().child(list).vertical_scrollbar(&self.sidebar_scroll))
            .when(self.select_mode, |column| column.child(self.render_select_bar(cx)))
    }
}
