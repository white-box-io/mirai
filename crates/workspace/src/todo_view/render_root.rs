use super::*;

impl Render for TodoView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.wants_focus {
            self.wants_focus = false;
            window.focus(&self.focus, cx);
        }
        let palette = ::theme::palette(cx);
        let width = root_width();
        let compact = width > 0. && width < COMPACT_BELOW;
        let narrow = width > 0. && width < NARROW_BELOW;
        let detail_open = self.tab == Tab::Issues && self.detail.is_some();
        let main = match self.tab {
            Tab::Issues => self.render_list(compact, cx),
            Tab::Notes => self.render_notes(compact, narrow, window, cx),
        };
        let body = if narrow && detail_open {
            h_flex().flex_1().min_h_0().child(self.render_detail(true, cx))
        } else {
            h_flex()
                .flex_1()
                .min_h_0()
                .child(div().flex_1().min_w_0().h_full().child(ui::motion::page_enter(div().size_full().child(main), if self.tab == Tab::Issues { "todo-issues-enter" } else { "todo-notes-enter" })))
                .when(detail_open, |body| body.child(self.render_detail_divider(cx)).child(ui::motion::pane_enter(div().flex_none().w(px(detail_width())).h_full().child(self.render_detail(false, cx)), "todo-detail-enter")))
        };
        v_flex()
            .id("todo-page")
            .key_context("Todo")
            .track_focus(&self.focus)
            .relative()
            .size_full()
            .bg(palette.panel)
            .text_color(palette.text)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| this.resize_detail(event.position.x, cx)))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, _| this.stop_resize()))
            .child(width_probe())
            .child(self.render_top_bar(compact, cx))
            .children(self.render_notice(cx))
            .child(body)
    }
}

impl crate::MiraiWindow {
    pub(crate) fn open_todo(&mut self, cx: &mut Context<Self>) {
        self.page = crate::Page::Todo;
        self.todo.update(cx, |todo, cx| todo.shown(cx));
        cx.notify();
    }
}

impl TodoView {
    /// The 5px strip on the detail panel's left edge that starts a resize drag.
    fn render_detail_divider(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = ::theme::palette(cx);
        let line = palette.line;
        let hover = palette.line_strong;
        div()
            .id("todo-detail-divider")
            .w(px(5.))
            .h_full()
            .flex_none()
            .cursor_col_resize()
            .flex()
            .justify_center()
            .child(div().w(px(1.)).h_full().bg(line))
            .hover(move |style| style.bg(hover))
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                this.start_resize();
                cx.stop_propagation();
            }))
    }
}
