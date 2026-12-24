use super::*;
use gpui_kit::component::Disableable as _;

const CHECKBOX_SIZE: Pixels = px(14.);

pub(super) fn select_checkbox(checked: bool, theme: &gpui_kit::component::theme::Theme) -> Div {
    let checkbox = div().flex_none().size(CHECKBOX_SIZE).rounded(ui::kit::tokens::radius_md()).flex().items_center().justify_center();
    if checked {
        checkbox.bg(theme.foreground).child(ui::mirai_icon("check").size(px(10.)).text_color(theme.background))
    } else {
        checkbox.border_1().border_color(theme.muted_foreground)
    }
}

impl MiraiWindow {
    /// A picked thread is highlighted; with nothing picked (outside select mode) the open thread is.
    pub(super) fn is_thread_row_selected(&self, thread_id: &str) -> bool {
        let picked = self.picked_threads.iter().any(|id| id == thread_id);
        picked || (!self.select_mode && self.picked_threads.is_empty() && self.selected_thread.as_deref() == Some(thread_id))
    }

    pub(crate) fn enter_select_mode(&mut self, first_pick: Option<String>, cx: &mut Context<Self>) {
        self.select_mode = true;
        if let Some(thread_id) = first_pick
            && !self.picked_threads.contains(&thread_id)
        {
            self.pick_anchor = Some(thread_id.clone());
            self.picked_threads.push(thread_id);
        }
        cx.notify();
    }

    pub(crate) fn exit_select_mode(&mut self, cx: &mut Context<Self>) {
        self.select_mode = false;
        self.picked_threads.clear();
        cx.notify();
    }

    fn select_all_threads(&mut self, cx: &mut Context<Self>) {
        self.picked_threads = self.visible_thread_order.clone();
        cx.notify();
    }

    pub(super) fn render_select_toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let muted = cx.theme().muted_foreground;
        h_flex()
            .h(px(30.))
            .flex_none()
            .mt(synara::SIDEBAR_ROW_GAP)
            .pl_2()
            .items_center()
            .child(div().flex_1().min_w_0().truncate().text_size(synara::ui_xs_size(cx)).font_weight(FontWeight::MEDIUM).text_color(muted).child(format!("{} selected", self.picked_threads.len())))
            .child(
                Button::new("select-all-threads")
                    .ghost()
                    .rounded(ui::kit::tokens::button_radius())
                    .label("Select all")
                    .on_click(cx.listener(|this, _, _, cx| this.select_all_threads(cx))),
            )
            .child(
                Button::new("cancel-select-mode")
                    .ghost()
                    .rounded(ui::kit::tokens::button_radius())
                    .label("Cancel")
                    .on_click(cx.listener(|this, _, _, cx| this.exit_select_mode(cx))),
            )
    }

    pub(super) fn render_select_bar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let count = self.picked_threads.len();
        h_flex()
            .flex_none()
            .w_full()
            .gap_2()
            .p_1p5()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(
                div().flex_1().child(
                    Button::new("select-archive")
                        .outline()
                        .w_full()
                        .label("Archive")
                        .disabled(count == 0)
                        .on_click(cx.listener(|this, _, _, cx| {
                            let thread_ids = this.picked_threads.clone();
                            this.archive_threads(thread_ids, cx);
                            this.exit_select_mode(cx);
                        })),
                ),
            )
            .child(
                div().flex_1().child(
                    Button::new("select-delete")
                        .danger()
                        .w_full()
                        .label(format!("Delete {count}"))
                        .disabled(count == 0)
                        .on_click(cx.listener(|this, _, window, cx| {
                            let thread_ids = this.picked_threads.clone();
                            this.confirm_delete_threads(thread_ids, window, cx);
                        })),
                ),
            )
    }
}
