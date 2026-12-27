//! Bottom bar: activity on the left with whatever has something to say, problem counts and editor status on the right.

use gpui_kit::component::h_flex;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use ui_probe::ProbeExt as _;

use crate::MiraiWindow;

mod activity_popover;
mod host_status;

pub(crate) use activity_popover::ActivityPopover;

const HEIGHT: Pixels = px(28.);

static APP_VERSION: std::sync::OnceLock<&'static str> = std::sync::OnceLock::new();

/// The app crate owns the version number; it hands it over once at start.
pub fn set_app_version(version: &'static str) {
    APP_VERSION.get_or_init(|| version);
}

pub(crate) fn app_version() -> Option<&'static str> {
    APP_VERSION.get().copied()
}

impl MiraiWindow {
    pub(crate) fn render_status_bar(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        // Notices show as a toast and in the bell's history, so the bar stays one quiet line.
        let palette = theme::palette(cx);
        let running = self.hub.read().running_thread_count();
        let editor_status = self.showing_file(cx).then(|| self.render_editor_status(cx)).flatten();
        let transfer_status = self.render_transfer_status(cx);
        // Notify mode downloads only when asked, so both pills finish through restart_to_update.
        let update_label = {
            let update = self.update_status.read(cx);
            match update.event {
                Some(updater::UpdateEvent::Downloaded { .. }) => Some("Restart to update"),
                Some(updater::UpdateEvent::UpdateAvailable { .. }) if update.mode == updater::UpdateMode::Notify => Some("Update and restart"),
                _ => None,
            }
        };
        let has_extension_items = self.ext_host.read(cx).status_items().iter().any(|item| !item.text.is_empty());
        let extension_items = has_extension_items.then(|| self.ext_host.update(cx, |host, cx| host.render_status_items(cx)));
        h_flex()
            .probe("status-bar", "panel", "")
            .h(HEIGHT)
            .flex_none()
            .px(px(14.))
            .gap(px(16.))
            .items_center()
            .border_t_1()
            .border_color(palette.line)
            .text_size(ui::kit::tokens::text_ui_sm(cx))
            .text_color(palette.text_muted)
            .bg(palette.panel)
            .child(self.render_activity_item(running, cx))
            .when(ui_probe::agent_busy(), |row| row.child(status_segment("status-screen", cx).cursor_default().child("Agent is using the screen")))
            .children(extension_items)
            .children(self.ext_host.read(cx).progress_texts().into_iter().take(1).map(|text| status_segment("status-ext-progress", cx).cursor_default().child(ui::spinner(palette.text_muted)).child(text)))
            .children(self.render_host_status(cx))
            .children(transfer_status)
            .when_some(update_label, |row, label| row.child(status_segment("status-update", cx).child(label).on_click(|_, _, _| updater::restart_to_update())))
            .child(div().flex_1())
            .child(self.render_problem_counts(cx))
            .children(editor_status)
    }
}

/// The thin line between groups on the right of the bar.
pub(crate) fn status_divider(cx: &App) -> Div {
    div().flex_none().w(ui::kit::tokens::ONE_PX).h(px(12.)).bg(theme::palette(cx).line_strong)
}

/// One item of the bar: full height, and its words light up on hover.
pub(crate) fn status_segment(id: &'static str, cx: &App) -> Stateful<gpui::Div> {
    let hovered = theme::palette(cx).text;
    h_flex()
        .id(id)
        .h_full()
        .gap(px(6.))
        .items_center()
        .cursor_pointer()
        .hover(move |style| style.text_color(hovered))
}
