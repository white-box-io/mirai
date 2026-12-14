use super::*;

pub(super) fn remove_after_stop(project: &Path, race_id: &str, wait_for_stop: bool) -> Result<(), String> {
    if wait_for_stop {
        std::thread::sleep(STOP_GRACE);
    }
    race_git::remove_race(project, race_id)
}

impl Render for RaceView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let cards: Vec<AnyElement> = self.candidates.iter().enumerate().map(|(index, candidate)| self.render_candidate(index, candidate, cx).into_any_element()).collect();
        let notice = self.notice.clone().map(|text| div().text_xs().text_color(theme.warning).child(text));
        let body = v_flex().gap_3().p_3().child(div().text_sm().line_clamp(2).child(self.prompt.clone())).children(notice).children(cards);
        div().relative().size_full().child(div().id("race-results").size_full().overflow_y_scroll().track_scroll(&self.scroll).child(body)).vertical_scrollbar(&self.scroll)
    }
}

pub(crate) struct RaceFooter {
    view: Entity<RaceView>,
    _view_subscription: Subscription,
}

impl RaceFooter {
    pub(crate) fn new(view: Entity<RaceView>, cx: &mut Context<Self>) -> Self {
        let subscription = cx.observe(&view, |_, _, cx| cx.notify());
        Self { view, _view_subscription: subscription }
    }
}

impl Render for RaceFooter {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let busy = self.view.read(cx).busy;
        let view = self.view.clone();
        h_flex()
            .size_full()
            .px_4()
            .gap_2()
            .items_center()
            .justify_end()
            .child(div().flex_1().min_w_0().truncate().text_xs().text_color(cx.theme().muted_foreground).child("Nothing is pushed. Your files change only when you pick one."))
            .child(Button::new("race-discard").label("Discard all").outline().disabled(busy).on_click(move |_, _, cx| view.update(cx, |view, cx| view.discard_all(cx))))
    }
}
